//! The cages with the captive bros (`Cage`, a `BigBlock`), and the chains of those in
//! Hell (`ChainAnchor`, `Bouncy`).

use super::barrels::{count, grid};
use super::beefy_satan::place_hero;
use super::city_props::doodad;
use super::hanging::{furnish, stab};
use super::pipes::{hit, works};
use super::*;
use crate::chains::ChainLink;
use crate::corpse_cages::strike_cages;
use crate::decor::layer;
use crate::doodads::{ALIEN_CAGE, Cage, Rescue, update_rescue_cages};
use crate::terrain::{FallingBlock, blast_ground, update_block_collapse};

const JUNGLE: u8 = 0;
const HELL: u8 = 4;
const EARTH: u8 = 1;
const CRATE: u8 = 18;
/// The left column of the cage.
pub(super) const COL: usize = 10;
/// Its middle, and that of the chains.
pub(super) const X: f32 = COL as f32 * TILE + 8.0;
const CHAINS: [f32; 2] = [X - 8.0, X + 8.0];
const CEILING: usize = 8;

/// A cage whose lower cells are in `row`.
fn prison(theme: u8, row: usize, cells: &[(usize, usize, u8)]) -> App {
    cage_of(1, theme, row, cells)
}

/// The same for a cage that is a doodad of the type `dtype`.
pub(super) fn cage_of(dtype: u16, theme: u8, row: usize, cells: &[(usize, usize, u8)]) -> App {
    let mut app = works(cells);
    app.add_systems(
        Update,
        (
            strike_cages
                .after(crate::doodads::resolve_doodad_hits)
                .before(update_bullets),
            update_rescue_cages.after(update_block_collapse),
            crate::doodads::update_falling_blocks.after(update_rescue_cages),
        ),
    );
    furnish(
        &mut app,
        theme,
        doodad(dtype, 0, COL as i32, row as i32 + 1),
    );
    step_app(&mut app, PlayerInput::default());
    app
}

/// One that hangs from a ceiling.
fn hanging(row: usize) -> App {
    let ceiling: Vec<_> = (0..20).map(|x| (x, CEILING, EARTH)).collect();
    prison(HELL, row, &ceiling)
}

/// Where the bars are while they are whole.
pub(super) fn bars(app: &mut App) -> Option<Vec2> {
    let world = app.world_mut();
    let mut cages = world.query::<(&Cage, &Transform, &Visibility)>();
    let (cage, tf, vis) = cages.single(world).unwrap();
    assert_eq!(cage.broken, *vis == Visibility::Hidden);
    (!cage.broken).then(|| tf.translation.truncate())
}

/// Where the captive stands, and whether he is free.
pub(super) fn captive(app: &mut App) -> (Vec2, bool) {
    let world = app.world_mut();
    let mut captives = world.query::<(&Rescue, &Transform)>();
    let (captive, tf) = captives.single(world).unwrap();
    let feet = tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
    (feet, captive.freed)
}

/// The links of both chains from below, with their depths.
fn links(app: &mut App) -> [Vec<(f32, f32)>; 2] {
    let world = app.world_mut();
    let mut found = world.query_filtered::<&Transform, With<ChainLink>>();
    let all: Vec<Vec3> = found.iter(world).map(|tf| tf.translation).collect();
    assert!(all.iter().all(|at| CHAINS.contains(&at.x)), "{all:?}");
    CHAINS.map(|x| {
        let chain = all.iter().filter(|at| at.x == x);
        let mut chain: Vec<_> = chain.map(|at| (at.y.round(), at.z)).collect();
        chain.sort_by(|a, b| a.0.total_cmp(&b.0));
        chain
    })
}

fn counts(app: &mut App) -> [usize; 2] {
    links(app).map(|chain| chain.len())
}

pub(super) fn covered(app: &App) -> Vec<(i32, i32)> {
    let cells = (0..8).flat_map(|y| (4..20).map(move |x| (x, y)));
    let is_bar = |&(x, y): &(i32, i32)| grid(app).is_solid(x, y) && grid(app).raw(x, y) == 0;
    cells.filter(is_bar).collect()
}

pub(super) fn wait(app: &mut App, seconds: f32) {
    run_for(app, seconds, PlayerInput::default());
}

/// He comes down on the cage from 20 px above it.
pub(super) fn land(app: &mut App, top: f32) {
    place_hero(app, Vec2::new(X, top + 20.0));
    let world = app.world_mut();
    let mut hero = world.query::<&mut Player>().single_mut(world).unwrap();
    (hero.vel, hero.grounded) = (Vec2::new(0.0, -100.0), false);
    wait(app, 0.35);
}

/// `PlaceCageBlocks`.
#[test]
fn a_cage_stands_in_the_way() {
    for theme in [JUNGLE, HELL] {
        let mut app = prison(theme, 1, &[]);
        let col = COL as i32;
        let cells = [(col, 1), (col + 1, 1), (col, 2), (col + 1, 2)];
        assert_eq!(covered(&app), cells);

        // Nobody opens it by walking into it, nor by standing on it.
        place_hero(&mut app, Vec2::new(X - 40.0, 8.0));
        run_for(&mut app, 0.4, hold(false, false, false, true));
        let (feet, ..) = player_state(&mut app);
        assert!((X - 24.0..X - 18.0).contains(&feet.x), "{feet}");
        land(&mut app, 40.0);
        let (feet, grounded, _) = player_state(&mut app);
        assert!(grounded && feet == Vec2::new(X, 40.0), "{feet}");
        assert_eq!(bars(&mut app), Some(Vec2::new(X, 24.0)));
        assert_eq!(captive(&mut app), (Vec2::new(X, 10.0), false));
    }
}

/// `health` 5, whichever cell the shots strike.
#[test]
fn a_cage_takes_five() {
    let mut app = prison(JUNGLE, 1, &[]);
    hit(&mut app, (COL, 1), 2);
    hit(&mut app, (COL + 1, 2), 2);
    wait(&mut app, 0.1);
    assert!(bars(&mut app).is_some());
    app.world_mut().resource_mut::<Messages<Sfx>>().clear();
    hit(&mut app, (COL, 2), 1);
    step_app(&mut app, PlayerInput::default());
    assert_eq!(bars(&mut app), None);
    assert!(captive(&mut app).1);
    assert_eq!(covered(&app), []);
    let mut sounds = app.world_mut().resource_mut::<Messages<Sfx>>();
    assert_eq!(sounds.drain().collect::<Vec<_>>(), [Sfx::TileBreakWood]);
    let mut looks = app.world_mut().resource_mut::<Messages<VfxEvent>>();
    let is_debris = |e: &VfxEvent| matches!(e, VfxEvent::CageDebris { .. });
    assert_eq!(looks.drain().filter(is_debris).count(), 1);
    assert_eq!(grid(&app).destroyed, 1);
}

/// `BroBase.TryMeleeTerrain`: `component.health`.
#[test]
fn a_stab_opens_a_cage() {
    let mut app = prison(JUNGLE, 1, &[]);
    place_hero(&mut app, Vec2::new(X - 23.0, 8.0));
    wait(&mut app, 0.1);
    assert!(bars(&mut app).is_some());
    stab(&mut app);
    assert_eq!(bars(&mut app), None);
}

#[test]
fn shots_and_blasts_open_a_cage() {
    let mut app = prison(JUNGLE, 1, &[]);
    place_hero(&mut app, Vec2::new(X - 60.0, 8.0));
    let fire = PlayerInput {
        fire_held: true,
        fire_just_pressed: true,
        ..default()
    };
    run_for(&mut app, 1.0, fire);
    assert_eq!(bars(&mut app), None);

    let mut app = prison(JUNGLE, 1, &[]);
    let at = Vec2::new(X - 20.0, 24.0);
    // `MapController.DamageGround` strikes it once, not in each of its cells.
    let mut ground = app.world_mut().resource_mut::<TerrainGrid>();
    let mut health = TerrainHealth::from_grid(&ground);
    blast_ground(&mut ground, &mut health, at, 40.0, 4);
    step_app(&mut app, PlayerInput::default());
    assert!(bars(&mut app).is_some());
    app.world_mut().write_message(Explosion {
        pos: at,
        radius: 40.0,
        damage: 10,
        ..default()
    });
    wait(&mut app, 0.1);
    assert_eq!(bars(&mut app), None);
}

/// `Cage.ShowBottomEdge` and `FallingBlock.CollapseSurroundingBlocksOnFall`: it does
/// not fall with what holds it but goes to pieces.
#[test]
fn a_cage_breaks_with_a_block_below_it() {
    for side in [0, 1] {
        let mut app = prison(JUNGLE, 3, &[(COL, 2, EARTH), (COL + 1, 2, EARTH)]);
        wait(&mut app, 0.2);
        assert!(bars(&mut app).is_some());
        hit(&mut app, (COL + side, 2), 9);
        step_app(&mut app, PlayerInput::default());
        assert_eq!(bars(&mut app), None, "{side}");
        assert_eq!(captive(&mut app).0.x, X);
    }
    let shelf = [(COL, 2, CRATE), (COL + 1, 2, EARTH), (COL, 1, EARTH)];
    let mut app = prison(JUNGLE, 3, &shelf);
    hit(&mut app, (COL, 1), 9);
    step_app(&mut app, PlayerInput::default());
    assert!(bars(&mut app).is_some());
    let falls = |app: &mut App| count::<FallingBlock>(app) == 1;
    super::barrels::wait_until(&mut app, "the crate falls", falls);
    step_app(&mut app, PlayerInput::default());
    assert_eq!(bars(&mut app), None);
}

/// `level_city1`: a cage without a block below it does not fall.
#[test]
fn a_cage_in_the_air_stays_there() {
    let mut app = prison(JUNGLE, 5, &[]);
    wait(&mut app, 0.5);
    assert_eq!(bars(&mut app), Some(Vec2::new(X, 88.0)));
}

/// `BigBlock.Collapse` disturbs the blocks above both of its columns.
#[test]
fn what_stands_on_a_cage_falls() {
    for col in [COL, COL + 1] {
        let mut app = prison(JUNGLE, 1, &[(col, 3, CRATE)]);
        wait(&mut app, 0.5);
        assert_eq!(count::<FallingBlock>(&mut app), 0);
        hit(&mut app, (COL, 1), 5);
        wait(&mut app, 0.7);
        assert_eq!(grid(&app).cells[3][col], 0, "{col}");
    }
}

/// An empty cage (`CageTemporary`) is as solid.
#[test]
fn an_empty_cage_is_a_cage() {
    let mut app = prison(JUNGLE, 1, &[]);
    let world = app.world_mut();
    let old: Vec<_> = world
        .query::<(Entity, &Cage)>()
        .iter(world)
        .map(|c| c.0)
        .collect();
    old.into_iter().for_each(|cage| _ = world.despawn(cage));
    furnish(&mut app, JUNGLE, doodad(2, 0, COL as i32, 2));
    step_app(&mut app, PlayerInput::default());
    assert_eq!(covered(&app).len(), 4);
    assert!(bars(&mut app).is_some());
    hit(&mut app, (COL, 1), 5);
    step_app(&mut app, PlayerInput::default());
    assert_eq!((covered(&app).len(), bars(&mut app)), (0, None));
}

/// `ChainAnchor.Start` for each column.
#[test]
fn a_cage_of_hell_hangs_on_two_chains() {
    let mut app = hanging(3);
    for chain in links(&mut app) {
        let heights: Vec<_> = chain.iter().map(|link| link.0).collect();
        // From the upper cell of the cage to the block.
        assert_eq!(heights[0], 72.0);
        assert!(
            heights.windows(2).all(|l| l[1] - l[0] == 6.0),
            "{heights:?}"
        );
        let last = *heights.last().unwrap();
        assert!((116.0..=124.0).contains(&last), "{last}");
        let depths = [chain[0].1, chain[1].1];
        assert_eq!(depths, [layer(4.0), layer(5.0)]);
    }
    let mut jungle = prison(JUNGLE, 3, &[(COL, CEILING, EARTH)]);
    assert_eq!(counts(&mut jungle), [0, 0]);

    // One of its columns stands on something, or both.
    let ceiling = [(COL, CEILING, EARTH), (COL + 1, CEILING, EARTH)];
    for (blocks, hangs) in [
        (&[(COL, 2, EARTH)][..], [false, true]),
        (&[(COL + 1, 2, EARTH)], [true, false]),
        (&[(COL, 2, EARTH), (COL + 1, 2, EARTH)], [false, false]),
    ] {
        let mut app = prison(HELL, 3, &[&ceiling[..], blocks].concat());
        assert_eq!(counts(&mut app).map(|count| count > 0), hangs);
    }
}

/// `Bouncy.StepOn` and `StrainChain`.
#[test]
fn the_third_landing_tears_the_chains_and_opens_the_cage() {
    let mut app = hanging(3);
    let whole = counts(&mut app);
    let weak = |app: &mut App| {
        let world = app.world_mut();
        let mut links = world.query_filtered::<&Sprite, With<ChainLink>>();
        let is_weak = |s: &&Sprite| s.rect.unwrap().min.x == 8.0;
        links.iter(world).filter(is_weak).count()
    };
    for landing in 1..=2 {
        place_hero(&mut app, Vec2::new(X, 80.0));
        let world = app.world_mut();
        let mut hero = world.query::<&mut Player>().single_mut(world).unwrap();
        (hero.vel, hero.grounded) = (Vec2::new(0.0, -200.0), false);
        let mut swing = [0.0_f32; 2];
        for _ in 0..30 {
            step_app(&mut app, PlayerInput::default());
            let lifts = [
                bars(&mut app).unwrap().y - 56.0,
                captive(&mut app).0.y - 42.0,
            ];
            assert_eq!(lifts[0], lifts[1], "he sways with it");
            swing = [swing[0].min(lifts[0]), swing[1].max(lifts[0])];
        }
        assert!(swing[0] < -0.7 && swing[1] > 0.7, "{swing:?}");
        assert_eq!(counts(&mut app), whole);
        assert_eq!(weak(&mut app), 2 * (landing - 1));
        assert!(covered(&app).len() == 4);
    }
    land(&mut app, 72.0);
    wait(&mut app, 0.6);
    assert_eq!(bars(&mut app), None);
    assert!(captive(&mut app).1);
    // What is above the weak links still hangs.
    for (rest, whole) in counts(&mut app).into_iter().zip(whole) {
        assert!((1..whole).contains(&rest), "{rest} of {whole}");
    }
}

/// `Bouncy.StepOn` asks only the first chain.
#[test]
fn a_cage_with_its_left_side_on_a_block_does_not_bounce() {
    let ceiling = [(COL, CEILING, EARTH), (COL + 1, CEILING, EARTH)];
    for (block, bounces) in [(COL, false), (COL + 1, true)] {
        let blocks = [&ceiling[..], &[(block, 2, EARTH)]].concat();
        let mut app = prison(HELL, 3, &blocks);
        place_hero(&mut app, Vec2::new(X, 80.0));
        let world = app.world_mut();
        let mut hero = world.query::<&mut Player>().single_mut(world).unwrap();
        (hero.vel, hero.grounded) = (Vec2::new(0.0, -200.0), false);
        let mut jangles = 0;
        for _ in 0..12 {
            step_app(&mut app, PlayerInput::default());
            let mut sounds = app.world_mut().resource_mut::<Messages<Sfx>>();
            jangles += sounds.drain().filter(|&s| s == Sfx::ChainJangle).count();
        }
        assert_eq!(jangles > 0, bounces, "{block}");
    }
}

/// The right chain calls `CollapseForced`, and the left one lets the right one go
/// first (`BroforceObject.Disturb`).
#[test]
fn either_chain_opens_the_cage() {
    for side in [0, 1] {
        let mut app = hanging(3);
        let whole = counts(&mut app);
        let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
        grid.cells[CEILING][COL + side] = 0;
        // The links go one by one, 0.05 s each.
        wait(&mut app, 0.1);
        assert!(bars(&mut app).is_some());
        assert!(counts(&mut app)[side] < whole[side]);
        assert_eq!(counts(&mut app)[1 - side], whole[1 - side]);
        wait(&mut app, 0.6);
        assert_eq!(bars(&mut app), None);
        assert!(captive(&mut app).1);
        let rest = counts(&mut app);
        assert_eq!(rest[side], 0);
        let lost = whole[1 - side] - rest[1 - side];
        assert_eq!(lost, 1 - side, "the lowest link of the right chain");
    }
}

/// The right side has no chain that could go, so it stays on its block.
#[test]
fn a_cage_on_a_block_does_not_need_its_left_chain() {
    let ceiling = [(COL, CEILING, EARTH), (COL + 1, CEILING, EARTH)];
    let blocks = [&ceiling[..], &[(COL + 1, 2, EARTH)]].concat();
    let mut app = prison(HELL, 3, &blocks);
    app.world_mut().resource_mut::<TerrainGrid>().cells[CEILING][COL] = 0;
    wait(&mut app, 0.8);
    assert_eq!(counts(&mut app), [0, 0]);
    assert!(bars(&mut app).is_some());
}

#[test]
fn a_bullet_cuts_a_chain() {
    let mut app = hanging(3);
    let whole = counts(&mut app);
    let mut def = bro_defs::by_id(0).unwrap().projectile;
    def.life = 1.0;
    app.world_mut().spawn((
        Bullet {
            vel: Vec2::new(300.0, 0.0),
            life: 1.0,
            anim_time: 0.0,
            def,
            pierce_left: 1,
            hit_cooldown: 0.0,
        },
        Sprite::default(),
        Transform::from_xyz(X - 40.0, 90.0, 0.0),
    ));
    wait(&mut app, 0.15);
    let cut = counts(&mut app);
    assert!(cut[0] < whole[0] && cut[1] < whole[1], "{cut:?}");
    assert_eq!(bullets(&mut app).len(), 1, "it flies on");
    wait(&mut app, 0.6);
    assert_eq!(bars(&mut app), None);
}

/// The chains of a cage that was shot to pieces stay where they are.
#[test]
fn the_chains_outlast_the_cage() {
    let mut app = hanging(3);
    let whole = counts(&mut app);
    hit(&mut app, (COL, 3), 5);
    wait(&mut app, 0.5);
    assert_eq!(bars(&mut app), None);
    assert_eq!(counts(&mut app), whole);
}

/// Every cage of the campaign is in its four cells.
#[test]
fn the_cages_of_the_campaign_are_blocks() {
    let mut found = 0;
    for (i, mission) in crate::level::CAMPAIGN_MISSIONS.iter().enumerate() {
        let level = crate::level::load_mission_level(&local_assets_dir(), i);
        let grid = TerrainGrid::from_level(&level);
        let is_cage = |d: &&crate::level::Doodad| matches!(d.dtype, 1 | 2 | ALIEN_CAGE);
        for d in level.doodads.iter().filter(is_cage) {
            found += 1;
            let cells = [(0, 0), (1, 0), (0, -1), (1, -1)];
            let is_solid = |(dx, dy)| grid.is_solid(d.x + dx, d.y + dy);
            assert!(cells.into_iter().all(is_solid), "{} {d:?}", mission.id);
        }
    }
    assert!(found > 50, "{found}");
}
