//! Small cages with a prisoner (`SmallCageBlock`).

use super::barrels::{count, grid, push_until, rolled_to, shelf, wait_until};
use super::beefy_satan::place_hero;
use super::pipes::{hit, works};
use super::*;
use crate::assets::decor_prefabs::Bits;
use crate::doodads::{DoodadSprites, Mook, update_falling_blocks};
use crate::terrain::{FallingBlock, RollingBarrel, update_block_collapse};
use crate::villagers::{Villager, free_prisoners};

const EARTH: u8 = 1;
const CAGE: u8 = 53;
/// Far from the hero in column 3.
const COL: usize = 10;
const X: f32 = COL as f32 * TILE;
/// Where the block stands on a shelf.
const ON_SHELF: (usize, usize) = (4, 5);

fn prison(cells: &[(usize, usize, u8)]) -> App {
    let mut app = works(cells);
    let fall = update_falling_blocks
        .after(update_block_collapse)
        .before(update_barrel_explosions);
    app.add_systems(Update, (fall, free_prisoners.after(update_falling_blocks)));
    app
}

fn prisoners(app: &mut App) -> Vec<Vec2> {
    let world = app.world_mut();
    let mut found = world.query_filtered::<&Transform, With<Villager>>();
    let feet = |tf: &Transform| tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
    found.iter(world).map(feet).collect()
}

fn rising(prisoners: Query<&Villager>) {
    assert_eq!(prisoners.single().unwrap().vel(), Vec2::new(0.0, 40.0));
}

/// `health` 2, `occupant`, and `MakeEffects`.
#[test]
fn a_cage_sets_its_prisoner_free() {
    let mut app = prison(&[(COL, 1, CAGE)]);
    hit(&mut app, (COL, 1), 1);
    run_for(&mut app, 0.1, PlayerInput::default());
    assert_eq!(grid(&app).cells[1][COL], CAGE);
    assert_eq!(prisoners(&mut app), []);
    let world = app.world_mut();
    world.resource_mut::<Messages<VfxEvent>>().clear();
    world.resource_mut::<Messages<Sfx>>().clear();
    hit(&mut app, (COL, 1), 1);
    run_for(&mut app, 0.02, PlayerInput::default());
    assert_eq!(grid(&app).cells[1][COL], 0);
    let world = app.world_mut();
    let mut effects = world.resource_mut::<Messages<VfxEvent>>();
    let is_metal = |e: &VfxEvent| matches!(e, VfxEvent::Bits { bits, .. } if *bits == Bits::Metal);
    assert_eq!(effects.drain().filter(is_metal).count(), 1);
    let mut sounds = world.resource_mut::<Messages<Sfx>>();
    assert_eq!(sounds.drain().collect::<Vec<_>>(), [Sfx::TileBreakWood]);
    run_for(&mut app, 0.02, PlayerInput::default());
    assert_eq!(prisoners(&mut app), [Vec2::new(X, TILE)]);
    // `yI` 40.
    app.world_mut().run_system_cached(rising).unwrap();
    run_for(&mut app, 1.0, PlayerInput::default());
    assert_eq!(prisoners(&mut app).len(), 1);
}

/// `Land`.
#[test]
fn a_cage_breaks_where_it_lands() {
    let mut app = prison(&[(COL, 5, CAGE), (COL, 4, EARTH)]);
    hit(&mut app, (COL, 4), 9);
    wait_until(&mut app, "it falls", |app| count::<FallingBlock>(app) == 1);
    wait_until(&mut app, "he is out", |app| prisoners(app).len() == 1);
    assert_eq!(count::<FallingBlock>(&mut app), 0);
    assert_eq!(grid(&app).cells[1][COL], 0);
    let at = prisoners(&mut app)[0];
    assert!((at - Vec2::new(X, TILE)).length() < 1.0, "{at}");
}

/// `HitUnits`: 10 of damage to an enemy, and none to a hero.
#[test]
fn a_falling_cage_breaks_on_whoever_is_below() {
    let below = Vec2::new(X, 8.0);
    for is_hero in [false, true] {
        let mut app = prison(&[(COL, 7, CAGE), (COL, 6, EARTH)]);
        let mook = (!is_hero).then(|| spawn_mook(&mut app, below, 3));
        if let Some(mook) = mook {
            app.world_mut().get_mut::<Mook>(mook).unwrap().stun = 60.0;
        } else {
            place_hero(&mut app, below);
        }
        hit(&mut app, (COL, 6), 9);
        wait_until(&mut app, "he is out", |app| prisoners(app).len() == 1);
        let at = prisoners(&mut app)[0].y;
        assert!(at > TILE + 2.0, "above the floor: {at}");
        assert!(mook.is_none_or(|mook| app.world().get::<Mook>(mook).is_none()));
        let world = app.world_mut();
        assert!(!world.query::<&PlayerLife>().single(world).unwrap().dead);
    }
}

/// `FallingBlock.Push`: a push rolls it a cell further, and over the edge it falls.
#[test]
fn a_cage_can_be_pushed() {
    let (col, row) = ON_SHELF;
    let mut app = shelf(CAGE, col + 1, 0, |_| {});
    app.add_systems(Update, free_prisoners);
    push_until(&mut app, "it rolls", rolled_to(col + 1, CAGE));
    assert_eq!(grid(&app).rolled[&(col + 1, row)].turns, -1);
    push_until(&mut app, "it falls", |app| count::<FallingBlock>(app) == 1);
    assert_eq!(prisoners(&mut app), []);
}

#[test]
fn a_shot_opens_a_rolling_cage() {
    let mut app = shelf(CAGE, 20, 0, |_| {});
    app.init_resource::<DoodadSprites>();
    app.add_systems(Update, free_prisoners);
    push_until(&mut app, "it rolls", |app| count::<RollingBarrel>(app) == 1);
    let world = app.world_mut();
    let mut rolling = world.query_filtered::<&Transform, With<RollingBarrel>>();
    let at = *rolling.single(world).unwrap();
    let bullet = Bullet {
        vel: Vec2::ZERO,
        life: 0.5,
        anim_time: 0.0,
        def: bro_defs::BROS[0].projectile,
        pierce_left: 1,
        hit_cooldown: 0.0,
    };
    world.spawn((bullet, Sprite::default(), at));
    wait_until(&mut app, "he is out", |app| prisoners(app).len() == 1);
    assert_eq!(count::<RollingBarrel>(&mut app), 0);
}
