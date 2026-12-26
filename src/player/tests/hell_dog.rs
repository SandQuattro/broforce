//! The dogs of Hell (`HellDog`, `DogAI`, `HellDogEgg`).

use super::hanging::{furnish, hall};
use super::*;
use crate::doodads::{
    DoodadSprites, Mook, MookExtra, MookKind, spawn_mook_corpse, spawn_mook_entity,
    update_mook_corpses, update_mooks,
};
use crate::hell_dog::{
    HellDog, HellDogEgg, feed_hell_dogs, grow_hell_dogs, lead_hell_dogs, update_hell_dog_eggs,
};
use crate::level::Doodad;
use crate::undead::{Undead, animate_rising, raise_undead};

const HELL: u8 = 4;

/// A hall of 20 cells with a hero at its left end.
fn kennel() -> App {
    let mut app = hall(0, None);
    app.add_systems(
        Update,
        (
            lead_hell_dogs.before(update_mooks),
            (feed_hell_dogs, update_hell_dog_eggs, grow_hell_dogs)
                .chain()
                .after(update_mooks)
                .before(update_mook_corpses),
            (raise_undead, animate_rising)
                .chain()
                .after(update_mook_corpses),
        ),
    );
    app
}

fn wait(app: &mut App, seconds: f32) {
    run_for(app, seconds, PlayerInput::default());
}

fn put_mook(app: &mut App, x: f32, kind: MookKind) -> Entity {
    let feet = Vec2::new(x, 8.0);
    let sprites = DoodadSprites::default();
    let world = app.world_mut();
    let commands = &mut world.commands();
    let mook = spawn_mook_entity(commands, &sprites, feet, kind, false, false);
    world.flush();
    mook
}

fn put_corpse(app: &mut App, x: f32, kind: MookKind) -> Entity {
    let at = Vec2::new(x, 8.0 + SPRITE_OFFSET_Y);
    let sprites = DoodadSprites::default();
    let world = app.world_mut();
    let commands = &mut world.commands();
    let corpse = spawn_mook_corpse(commands, Some(&sprites), at, Vec2::ZERO, 1.0, kind, Some(0));
    world.flush();
    corpse.unwrap()
}

fn is_there(app: &App, entity: Entity) -> bool {
    app.world().get_entity(entity).is_ok()
}

fn x_of(app: &App, entity: Entity) -> f32 {
    app.world().get::<Transform>(entity).unwrap().translation.x
}

fn cell_of(app: &App, entity: Entity) -> (usize, usize) {
    let rect = app.world().get::<Sprite>(entity).unwrap().rect.unwrap();
    let corner = rect.min / BODY_SIZE;
    (corner.x as usize, corner.y as usize)
}

fn eggs(app: &mut App) -> Vec<Vec2> {
    let world = app.world_mut();
    let mut q = world.query::<&HellDogEgg>();
    q.iter(world).map(|egg| egg.vel).collect()
}

fn dogs(app: &mut App) -> Vec<Entity> {
    let world = app.world_mut();
    let mut q = world.query_filtered::<Entity, With<HellDog>>();
    q.iter(world).collect()
}

/// `HellDogAI.DogWillCheckForCorpses`: the food comes before the hero.
#[test]
fn a_hell_dog_goes_to_a_corpse_and_leaves_the_hero_alone() {
    let mut app = kennel();
    let dog = put_mook(&mut app, 130.0, MookKind::HellDog);
    let corpse = put_corpse(&mut app, 224.0, MookKind::Regular);
    wait(&mut app, 1.4);
    assert!((x_of(&app, dog) - 224.0).abs() < 8.0, "{}", x_of(&app, dog));
    assert_eq!(cell_of(&app, dog).1, 1);
    assert!(cell_of(&app, dog).0 >= 15, "{:?}", cell_of(&app, dog));
    assert!(is_there(&app, corpse));
}

/// `Map.CheckForCorpse`: 128 px, and nothing solid in the way.
#[test]
fn a_hell_dog_smells_no_corpse_that_is_far_or_behind_a_wall() {
    for (corpse_x, wall) in [(280.0, None), (224.0, Some(11))] {
        let mut app = kennel();
        if let Some(col) = wall {
            let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
            for row in &mut grid.cells[1..5] {
                row[col] = 1;
            }
        }
        let dog = put_mook(&mut app, 140.0, MookKind::HellDog);
        put_corpse(&mut app, corpse_x, MookKind::Regular);
        wait(&mut app, 0.5);
        assert!(x_of(&app, dog) < 140.0, "he runs at the hero");
    }
}

/// `DogAI.DoAttractedThink`: he follows the corpse he has smelt, and jumps
/// where something blocks him.
#[test]
fn a_hell_dog_jumps_over_a_step_to_the_corpse() {
    let mut app = kennel();
    let dog = put_mook(&mut app, 150.0, MookKind::HellDog);
    let corpse = put_corpse(&mut app, 224.0, MookKind::Regular);
    step_app(&mut app, PlayerInput::default());
    let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
    grid.cells[1][12..].fill(1);
    let mut tf = app.world_mut().get_mut::<Transform>(corpse).unwrap();
    tf.translation.y += 16.0;
    wait(&mut app, 1.5);
    assert!((x_of(&app, dog) - 224.0).abs() < 8.0, "{}", x_of(&app, dog));
}

/// Dog and corpse in one cell. Runs until the corpse is gone.
fn feast(app: &mut App, kind: MookKind) -> (Entity, f32) {
    let dog = put_mook(app, 208.0, MookKind::HellDog);
    let corpse = put_corpse(app, 208.0, kind);
    let mut frames = 0;
    while is_there(app, corpse) {
        step_app(app, PlayerInput::default());
        frames += 1;
        assert!(frames < 600, "he does not eat it");
    }
    (dog, frames as f32 / 60.0)
}

/// A bite in each 5 frames of 0.07774 s; the sixth bursts the corpse.
#[test]
fn six_bites_finish_a_corpse_and_the_dog_gives_birth() {
    let mut app = kennel();
    let (dog, time) = feast(&mut app, MookKind::Regular);
    // The sixth frame with `frame % 5 == 3` is 28.
    assert!((time - 28.0 * 0.07774).abs() < 0.1, "{time}");

    let mut thrown = vec![];
    let mut cells = vec![];
    for _ in 0..240 {
        let before = eggs(&mut app).len();
        step_app(&mut app, PlayerInput::default());
        let now = eggs(&mut app);
        if now.len() > before {
            thrown.push(now[now.len() - 1]);
        }
        cells.push(cell_of(&app, dog));
    }
    let sides: Vec<_> = thrown.iter().map(|vel| vel.x).collect();
    assert_eq!(sides, [150.0, -150.0, 75.0, -75.0]);
    assert!(thrown.iter().all(|vel| (250.0..=400.0).contains(&vel.y)));
    assert!(
        cells
            .iter()
            .skip(5)
            .all(|&(col, row)| row == 7 && col <= 10)
    );
}

/// `HellDogEgg.MakeEffects` and `GrowFromEgg`.
#[test]
fn eggs_hatch_on_the_ground_into_dogs_with_smaller_litters() {
    let mut app = kennel();
    let (mother, _) = feast(&mut app, MookKind::Regular);
    while dogs(&mut app).len() < 2 {
        step_app(&mut app, PlayerInput::default());
    }
    let child = dogs(&mut app).into_iter().find(|&dog| dog != mother);
    let child = child.unwrap();
    assert_eq!(app.world().get::<HellDog>(child).unwrap().litter, 2);
    assert_eq!(app.world().get::<HellDog>(mother).unwrap().litter, 4);
    let mut cells = vec![];
    let x = x_of(&app, child);
    for _ in 0..55 {
        cells.push(cell_of(&app, child));
        assert_eq!(x_of(&app, child), x);
        step_app(&mut app, PlayerInput::default());
    }
    cells.dedup();
    let mut expected: Vec<_> = (0..9).map(|col| (col, 9)).collect();
    expected.push((0, 0));
    assert_eq!(cells, expected);
    wait(&mut app, 4.0);
    assert_eq!(eggs(&mut app).len(), 0);
    assert_eq!(dogs(&mut app).len(), 5);
}

/// `spittingBabies` stays on: a mother sits at the next corpse and eats
/// nothing.
#[test]
fn a_hell_dog_gives_birth_once() {
    let mut app = kennel();
    let (mother, _) = feast(&mut app, MookKind::Regular);
    wait(&mut app, 9.0);
    for dog in dogs(&mut app) {
        if dog != mother {
            app.world_mut().despawn(dog);
        }
    }
    let x = x_of(&app, mother);
    let corpse = put_corpse(&mut app, x, MookKind::Regular);
    wait(&mut app, 5.0);
    assert!(is_there(&app, corpse));
    assert_eq!(cell_of(&app, mother), (0, 7));
    assert_eq!(dogs(&mut app).len(), 1);
}

/// `Map.GetUnitCountInRange` has to be less than 10.
#[test]
fn a_hell_dog_gives_no_birth_in_a_crowd() {
    for (others, births) in [(8, true), (9, false)] {
        let mut app = kennel();
        for _ in 0..others {
            let mook = put_mook(&mut app, 208.0, MookKind::Regular);
            app.world_mut().get_mut::<Mook>(mook).unwrap().stun = 60.0;
        }
        feast(&mut app, MookKind::Regular);
        wait(&mut app, 1.0);
        assert_eq!(!eggs(&mut app).is_empty(), births, "{others}");
    }
}

/// A bite is a hit of 0, and each hit starts the wait of an undead again.
#[test]
fn an_undead_does_not_rise_under_the_teeth_of_a_dog() {
    let mut app = kennel();
    let world = app.world_mut();
    let mut heroes = world.query_filtered::<&mut Transform, With<Player>>();
    heroes.single_mut(world).unwrap().translation.x = 150.0;
    let (_, time) = feast(&mut app, MookKind::Undead);
    assert!((time - 28.0 * 0.07774).abs() < 0.1, "{time}");
    let world = app.world_mut();
    assert_eq!(world.query::<&Undead>().iter(world).count(), 0);
    let mut mooks = world.query::<&MookExtra>();
    assert!(mooks.iter(world).all(|ex| ex.kind == MookKind::HellDog));
}

#[test]
fn a_hell_dog_leaves_the_meal_when_it_is_gone_or_when_he_panics() {
    let mut app = kennel();
    let dog = put_mook(&mut app, 128.0, MookKind::HellDog);
    let corpse = put_corpse(&mut app, 128.0, MookKind::Regular);
    wait(&mut app, 1.0);
    assert_eq!(cell_of(&app, dog).1, 1);
    app.world_mut().despawn(corpse);
    wait(&mut app, 1.0);
    assert!(x_of(&app, dog) < 120.0, "he runs at the hero");

    let mut app = kennel();
    let dog = put_mook(&mut app, 208.0, MookKind::HellDog);
    put_corpse(&mut app, 208.0, MookKind::Regular);
    wait(&mut app, 1.0);
    let mut ex = app.world_mut().get_mut::<MookExtra>(dog).unwrap();
    ex.panic = 0.5;
    ex.panic_dir = 1.0;
    wait(&mut app, 0.4);
    assert!(x_of(&app, dog) > 215.0, "{}", x_of(&app, dog));
}

/// `HellDogEgg.Bounce`.
#[test]
fn an_egg_bounces_off_walls_and_ceilings() {
    let flies = |at: Vec2, vel: Vec2| {
        let mut app = kennel();
        let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
        for row in &mut grid.cells[0..9] {
            row[15] = 1;
        }
        grid.cells[6].fill(1);
        let egg = HellDogEgg::new(vel);
        let tf = Transform::from_translation(at.extend(0.0));
        let egg = app.world_mut().spawn((egg, tf)).id();
        for _ in 0..6 {
            step_app(&mut app, PlayerInput::default());
        }
        app.world().get::<HellDogEgg>(egg).unwrap().vel
    };
    let vel = flies(Vec2::new(226.0, 50.0), Vec2::new(150.0, 100.0));
    assert_eq!(vel.x, -60.0);
    let vel = flies(Vec2::new(160.0, 80.0), Vec2::new(100.0, 300.0));
    assert_eq!(vel.x, 75.0);
    assert!(vel.y < -100.0, "{vel}");
}

/// `HellEnemy` 0 of the levels.
#[test]
fn levels_have_hell_dogs() {
    let mut app = kennel();
    let (x, y, dtype, variation) = (17, 1, 74, 0);
    let doodad = Doodad {
        x,
        y,
        dtype,
        variation,
    };
    furnish(&mut app, HELL, doodad);
    step_app(&mut app, PlayerInput::default());
    let dog = dogs(&mut app)[0];
    let ex = app.world().get::<MookExtra>(dog).unwrap();
    assert_eq!((ex.kind, ex.hp), (MookKind::HellDog, 3));
}
