//! Blood on the blocks and on the back wall (`Block.Bloody`, `BloodSeepage`,
//! `BackgroundBloodSpray`).

use super::hanging::{furnish, hall};
use super::*;
use crate::assets::{L1TerrainSprites, local_assets_dir};
use crate::doodads::{Mook, MookExtra, MookKind};
use crate::gore::{BloodDrop, fly_drops, spawn_gore};
use crate::level::Doodad;
use crate::stains::{
    Coat, Side, Stain, WallSplat, dress_stains, grow_stains, splash_wall, stain_blocks, trail_blood,
};
use crate::terrain::{TerrainDirty, rebuild_terrain};
use crate::vfx::{VfxEvent, VfxSprites};

const BRICK: u8 = 2;
const SKULLS: u8 = 44;
/// `BloodSeepage.Bloody`: what one drop leaves.
const DROP: f32 = 0.01667;
const FAR: Vec2 = Vec2::new(200.0, 40.0);

/// A floor in the row 0, and nobody who moves but the bro.
fn stage() -> App {
    let mut app = bro_app(0);
    app.add_systems(Update, (trail_blood, stain_blocks, grow_stains).chain());
    app
}

/// A hall with a floor in the row 0 and a ceiling in the row 5.
fn stained_hall() -> App {
    let mut app = hall(0, Some(5));
    app.init_resource::<VfxSprites>();
    app.add_systems(
        Update,
        (
            spawn_gore,
            fly_drops,
            trail_blood,
            stain_blocks,
            grow_stains,
            splash_wall,
        )
            .chain()
            .after(crate::doodads::apply_explosions),
    );
    app
}

fn wait(app: &mut App, seconds: f32) {
    run_for(app, seconds, PlayerInput::default());
}

fn send(app: &mut App, event: VfxEvent) {
    app.world_mut().write_message(event);
    step_app(app, PlayerInput::default());
}

fn soak(app: &mut App, cell: (i32, i32), side: Side, fully: bool) {
    let kind = MookKind::Regular;
    let stain = VfxEvent::StainBlock {
        cell,
        side,
        kind,
        fully,
        drop: None,
    };
    send(app, stain);
}

fn set_block(app: &mut App, (col, row): (usize, usize), raw: u8) {
    app.world_mut().resource_mut::<TerrainGrid>().cells[row][col] = raw;
}

/// The cell, the side, the amount of blood, and how much of it shows.
fn stains(app: &mut App) -> Vec<((i32, i32), Side, f32, f32)> {
    let world = app.world_mut();
    let mut stains = world.query::<&Stain>();
    let stains = stains.iter(world);
    stains
        .map(|s| (s.cell, s.side, s.amount, s.shown))
        .collect()
}

fn amount(app: &mut App) -> f32 {
    let all = stains(app);
    assert_eq!(all.len(), 1, "{all:?}");
    all[0].2
}

fn is_near(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.001
}

/// `ParticleCollisionAnimator`: the block that a small drop hits gets a decal on
/// that side.
#[test]
fn a_drop_stains_the_side_that_it_hits() {
    for (vel, cell, side) in [
        (Vec2::new(0.0, -200.0), (12, 0), Side::Top),
        (Vec2::new(0.0, 400.0), (12, 5), Side::Bottom),
        (Vec2::new(400.0, 0.0), (13, 2), Side::Left),
        (Vec2::new(-400.0, 0.0), (11, 2), Side::Right),
    ] {
        let mut app = stained_hall();
        for col in [11, 13] {
            set_block(&mut app, (col, 2), 1);
        }
        let drop = VfxEvent::Blood {
            kind: MookKind::Regular,
            pos: Vec2::new(192.0, 32.0),
            count: 0,
            force: 0.0,
            vel,
        };
        send(&mut app, drop);
        for _ in 0..60 {
            if stains(&mut app).is_empty() {
                wait(&mut app, 0.02);
            }
        }
        let all = stains(&mut app);
        assert_eq!((all[0].0, all[0].1), (cell, side), "{vel}");
    }
}

/// `leavesDecals` of `RedBloodParticlesDots` is off.
#[test]
fn a_dot_of_blood_leaves_no_stain() {
    let mut app = stained_hall();
    let gush = VfxEvent::BloodGush {
        kind: MookKind::Regular,
        pos: FAR,
        vel: Vec2::new(300.0, 0.0),
        is_wound: true,
    };
    send(&mut app, gush);
    wait(&mut app, 3.0);
    assert_eq!(stains(&mut app), []);
}

/// The edge of earth gets every drop twice, and twice more on the lower side.
#[test]
fn earth_drinks_more_blood_than_brick() {
    let after = |drops: i32| (0..drops).fold(0.0, |sum, _| sum + DROP * (1.0 - 0.7 * sum));
    for (raw, side, drops) in [
        (BRICK, Side::Top, 1),
        (BRICK, Side::Bottom, 1),
        (1, Side::Top, 2),
        (1, Side::Left, 2),
        (1, Side::Bottom, 4),
    ] {
        let mut app = stained_hall();
        set_block(&mut app, (12, 2), raw);
        soak(&mut app, (12, 2), side, false);
        let once = amount(&mut app);
        assert!(is_near(once, after(drops)), "{raw} {side:?} {once}");
        soak(&mut app, (12, 2), side, false);
        let twice = amount(&mut app);
        assert!(is_near(twice, after(2 * drops)), "{raw} {side:?} {twice}");
    }
}

/// `BloodSeepage.Update`: a fifth in a second.
#[test]
fn a_stain_spreads_slowly() {
    let mut app = stained_hall();
    set_block(&mut app, (12, 0), BRICK);
    for _ in 0..30 {
        soak(&mut app, (12, 0), Side::Top, false);
    }
    let (_, _, amount, _) = stains(&mut app)[0];
    assert!((0.42..0.43).contains(&amount), "{amount}");
    let before = stains(&mut app)[0].3;
    wait(&mut app, 1.0);
    let after = stains(&mut app)[0].3;
    assert!((0.19..0.21).contains(&(after - before)), "{before} {after}");
    wait(&mut app, 4.0);
    let (_, _, amount, shown) = stains(&mut app)[0];
    assert!(is_near((amount - shown).max(0.0), 0.0), "{amount} {shown}");
}

/// `fully`: it begins at 0.7.
#[test]
fn a_flood_covers_the_side_at_once() {
    let mut app = stained_hall();
    soak(&mut app, (12, 0), Side::Top, true);
    let (_, _, amount, shown) = stains(&mut app)[0];
    assert_eq!(amount, 1.0);
    assert!((0.7..0.71).contains(&shown), "{shown}");
}

/// `Block.CanBloody`, and the blocks that have no `BloodySpray`.
#[test]
fn some_blocks_stay_clean() {
    let mut app = stained_hall();
    soak(&mut app, (12, 0), Side::Left, false);
    soak(&mut app, (12, 2), Side::Top, false);
    for raw in [16, 17, 42] {
        set_block(&mut app, (12, 2), raw);
        soak(&mut app, (12, 2), Side::Top, false);
    }
    assert_eq!(stains(&mut app), []);
}

#[test]
fn a_stain_goes_with_its_block() {
    for raw in [0, BRICK] {
        let mut app = stained_hall();
        set_block(&mut app, (12, 2), 1);
        soak(&mut app, (12, 2), Side::Top, true);
        soak(&mut app, (3, 0), Side::Top, true);
        set_block(&mut app, (12, 2), raw);
        wait(&mut app, 0.1);
        let left = stains(&mut app);
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].0, (3, 0));
    }
}

/// `TestVanDammeAnim.SprayBlood`: one ray, and two drops where it ends.
#[test]
fn a_torn_enemy_splashes_one_block() {
    let mut app = stage();
    for row in [0, 3] {
        app.world_mut().resource_mut::<TerrainGrid>().cells[row].fill(BRICK);
    }
    let gibs = VfxEvent::Gibs {
        kind: MookKind::Regular,
        headless: false,
        feet: Vec2::new(200.0, 8.0),
        vel: Vec2::ZERO,
        crushed: false,
    };
    let two_drops = 2.0 * DROP * (1.0 - 0.35 * DROP);
    for _ in 0..20 {
        if stains(&mut app).is_empty() {
            send(&mut app, gibs);
        }
    }
    assert!(is_near(amount(&mut app), two_drops));
    for _ in 0..40 {
        send(&mut app, gibs);
    }
    let sides = Vec::from_iter(stains(&mut app).iter().map(|s| s.1));
    assert!(sides.contains(&Side::Top), "{sides:?}");
    assert!(sides.contains(&Side::Bottom), "{sides:?}");
}

/// `EffectsController.SprayBlood`: 24 rays of 40 px.
#[test]
fn a_blast_of_blood_floods_the_blocks_around() {
    let mut app = stained_hall();
    let blast = VfxEvent::BloodBlast {
        kind: MookKind::HellBoomer,
        feet: Vec2::new(192.0, 8.0),
    };
    send(&mut app, blast);
    let all = stains(&mut app);
    let cols = Vec::from_iter(all.iter().map(|s| s.0.0));
    assert!(
        [11, 12, 13].iter().all(|col| cols.contains(col)),
        "{cols:?}"
    );
    assert!(cols.iter().all(|col| (10..15).contains(col)), "{cols:?}");
    assert!(
        all.iter().all(|s| s.1 == Side::Top && s.2 == 1.0),
        "{all:?}"
    );
}

/// `SkinnedMook.Update`: a drop every tenth of a second while he walks.
#[test]
fn an_enemy_without_skin_leaves_a_trail() {
    for (kind, speed, bleeds) in [
        (MookKind::Skinless, 60.0, true),
        (MookKind::Skinless, 0.0, false),
        (MookKind::Regular, 60.0, false),
    ] {
        let mut app = stage();
        app.world_mut().resource_mut::<TerrainGrid>().cells[0].fill(BRICK);
        let mook = spawn_mook(&mut app, Vec2::new(192.0, 8.0), 3);
        let mut e = app.world_mut().entity_mut(mook);
        e.get_mut::<MookExtra>().unwrap().kind = kind;
        let mut mook = e.get_mut::<Mook>().unwrap();
        (mook.vel.x, mook.grounded) = (speed, true);
        wait(&mut app, 0.55);
        let all = stains(&mut app);
        assert_eq!(all.len(), usize::from(bleeds), "{kind:?} {speed}");
        for (cell, side, amount, _) in all {
            assert_eq!((cell, side), ((12, 0), Side::Top));
            let drops = amount / DROP;
            assert!((4.5..6.1).contains(&drops), "{drops}");
        }
    }
}

/// `DoodadBloodPool.AttachDownwards`.
#[test]
fn a_pool_of_blood_floods_the_block_below() {
    let mut app = stained_hall();
    let pool = Doodad {
        x: 12,
        y: 1,
        dtype: 80,
        variation: 4,
    };
    furnish(&mut app, 4, pool);
    wait(&mut app, 0.1);
    let all = stains(&mut app);
    assert_eq!(all.len(), 1);
    assert_eq!((all[0].0, all[0].1, all[0].2), ((12, 0), Side::Top, 1.0));
}

/// `ParticleSpawner` of `BloodySpraybottom`.
#[test]
fn blood_drips_from_a_ceiling() {
    let mut app = stained_hall();
    soak(&mut app, (12, 0), Side::Top, false);
    wait(&mut app, 1.5);
    let world = app.world_mut();
    let mut drops = world.query_filtered::<&Transform, With<BloodDrop>>();
    assert_eq!(drops.iter(world).count(), 0, "a floor does not drip");

    soak(&mut app, (12, 5), Side::Bottom, false);
    let mut fallen = 0;
    for _ in 0..240 {
        step_app(&mut app, PlayerInput::default());
        let world = app.world_mut();
        for tf in drops.iter(world) {
            let at = tf.translation.truncate();
            assert!((185.0..199.0).contains(&at.x), "{at}");
            assert!(at.y < 72.0, "{at}");
            fallen += usize::from(at.y < 40.0);
        }
    }
    assert!(fallen > 0);
    assert_eq!(stains(&mut app).len(), 2, "a drip leaves no stain");
}

/// `BackgroundBloodSpray`: it stains the back wall, and ends where there is
/// none, or where a block stands before it.
#[test]
fn a_shot_enemy_splashes_the_back_wall() {
    let mut app = stained_hall();
    let gush = VfxEvent::BloodGush {
        kind: MookKind::Regular,
        pos: FAR,
        vel: Vec2::new(300.0, 0.0),
        is_wound: true,
    };
    for _ in 0..5 {
        send(&mut app, gush);
    }
    wait(&mut app, 0.5);
    let world = app.world_mut();
    let mut splats = world.query_filtered::<&Transform, With<WallSplat>>();
    assert_eq!(splats.iter(world).count(), 0, "no wall");

    let mut grid = world.resource_mut::<TerrainGrid>();
    for row in &mut grid.back {
        row[..14].fill(9);
    }
    for row in &mut grid.cells[1..5] {
        row[11] = 1;
    }
    let walls = grid.back.clone();
    for row in &mut grid.back {
        row.fill(crate::roofs::HUT);
    }
    for _ in 0..5 {
        send(&mut app, gush);
    }
    wait(&mut app, 0.5);
    let world = app.world_mut();
    assert_eq!(
        splats.iter(world).count(),
        0,
        "the posts of a hut are no wall"
    );

    world.resource_mut::<TerrainGrid>().back = walls;
    for _ in 0..20 {
        send(&mut app, gush);
    }
    wait(&mut app, 0.5);
    let world = app.world_mut();
    let spots = Vec::from_iter(splats.iter(world).map(|tf| tf.translation.truncate()));
    assert!((30..200).contains(&spots.len()), "{}", spots.len());
    let on_wall = |at: &Vec2| (184.0..216.0).contains(&at.x) && at.y > 8.0;
    assert!(spots.iter().all(on_wall), "{spots:?}");
    let first = |at: &&Vec2| at.distance(FAR) < 0.01;
    assert_eq!(spots.iter().filter(first).count(), 20);

    // A block that bleeds does not stain it.
    let before = splats.iter(world).count();
    let VfxEvent::BloodGush { kind, pos, vel, .. } = gush else {
        unreachable!()
    };
    let gush = VfxEvent::BloodGush {
        kind,
        pos,
        vel,
        is_wound: false,
    };
    for _ in 0..20 {
        send(&mut app, gush);
    }
    wait(&mut app, 0.5);
    let world = app.world_mut();
    assert_eq!(splats.iter(world).count(), before);
}

/// The blood lies on the very edge that is drawn, also after a rebuild, and
/// comes through more and more.
#[test]
fn a_stain_covers_the_edge_of_the_block() {
    let mut app = stained_hall();
    let mut images = Assets::<Image>::default();
    let art = L1TerrainSprites::load(&local_assets_dir(), &mut images);
    app.insert_resource(art);
    let nothing = Doodad {
        x: 1,
        y: 1,
        dtype: 0,
        variation: 0,
    };
    furnish(&mut app, 0, nothing);
    set_block(&mut app, (12, 0), 1);
    set_block(&mut app, (12, 2), BRICK);
    app.insert_resource(TerrainDirty(true));
    let schedule = (rebuild_terrain, dress_stains).chain().after(grow_stains);
    app.add_systems(Update, schedule);
    soak(&mut app, (12, 0), Side::Top, true);
    soak(&mut app, (12, 2), Side::Left, true);
    set_block(&mut app, (14, 2), SKULLS);
    soak(&mut app, (14, 2), Side::Top, true);
    assert_eq!(stains(&mut app).len(), 3);
    // An edge of earth is a piece of its own, bricks have none, and skulls show no
    // blood.
    let mut look = || {
        app.world_mut().resource_mut::<TerrainDirty>().0 = true;
        wait(&mut app, 0.5);
        let world = app.world_mut();
        let mut coats = world.query_filtered::<(Has<ChildOf>, &Sprite), With<Coat>>();
        let coats = coats.iter(world).map(|(on_edge, s)| (on_edge, s.rect));
        let mut coats = Vec::from_iter(coats.map(|(on_edge, rect)| (on_edge, rect.unwrap())));
        coats.sort_by_key(|coat| coat.0);
        let [brick, earth] = coats.try_into().unwrap();
        assert_eq!((brick.0, earth.0), (false, true));
        [brick.1, earth.1]
    };
    for (young, old) in look().into_iter().zip(look()) {
        assert_eq!(young.size(), old.size());
        let stages = (old.min.x - young.min.x) / old.width();
        assert!((3.9..6.1).contains(&stages), "{stages}");
    }
}

/// The lists of blood go by the numbers of the edges.
#[test]
fn every_edge_of_earth_has_its_blood() {
    let mut images = Assets::<Image>::default();
    let sets = L1TerrainSprites::load(&local_assets_dir(), &mut images).sets;
    for set in [
        &sets.earth_fg,
        &sets.cave_rock_fg,
        &sets.cave_earth_fg,
        &sets.hell_earth,
        &sets.hell_rock,
    ] {
        let blood = &set.blood;
        for (edges, blood) in [
            (&set.top_edges_open, &blood.top_open),
            (&set.top_edges, &blood.top),
            (&set.bottom_edges, &blood.bottom),
            (&set.left_edges, &blood.left),
            (&set.right_edges, &blood.right),
            (&set.bottom_decorations, &blood.vines),
        ] {
            assert_eq!(edges.len(), blood.len());
            for (edge, blood) in edges.iter().zip(blood) {
                assert_eq!(edge.center, blood.piece.center);
                assert_eq!(edge.size, blood.piece.size);
            }
        }
    }
}
