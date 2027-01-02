//! The long grass (`DoodadGrass`, `WobbleSprite`, `DamageableScenery`).

use super::acrobatics::land;
use super::beefy_satan::place_hero;
use super::block_fires::{CRATE, flames};
use super::city_props::doodad;
use super::*;
use std::collections::HashSet;

use crate::assets::decor_prefabs::Bits;
use crate::block_fires::burn_blocks;
use crate::blood_pool::{Fluid, fill_pit};
use crate::decor::{GRASS, sheets, spawn_decor};
use crate::doodads::{
    DoodadSprites, EnemyBullet, Mook, MookExtra, MookKind, burn_units, update_mooks,
};
use crate::footsteps::{Move, Tread, Walker};
use crate::gore::{fly_drops, spawn_gore};
use crate::grass::{Blade, Sway, cut_grass, draw_grass, hide_in_grass, stain_grass, sway_grass};
use crate::level::Doodad;
use crate::stains::{Side, stain_blocks};
use crate::vfx::{DebrisParticle, Leaf, VfxEvent, VfxSprites, spawn_vfx};

const FLOOR: f32 = 8.0;
/// The columns of a meadow.
const MEADOW: std::ops::RangeInclusive<i32> = 6..=9;
/// Its middle.
const WITHIN: Vec2 = Vec2::new(7.5 * TILE, FLOOR);
const FRAME: f32 = 1.0 / 60.0;

fn duck() -> PlayerInput {
    hold(false, true, false, false)
}

/// How a part of a clump looks: where its picture begins in the sheet, how many px
/// its top leans to the right, and its tint.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Look {
    left: f32,
    lean: f32,
    tint: f32,
    is_bloody: bool,
}

/// The pictures of the bloody parts.
#[derive(Resource)]
struct Blooded(HashSet<Handle<Image>>);

/// What has burst and sounded since the last call.
#[derive(Resource, Default)]
struct Noted {
    bits: Vec<Bits>,
    bit: Vec<(Bits, Vec2, Vec2)>,
    sounds: Vec<Sfx>,
    /// Those who have landed on something hard.
    landed: Vec<Walker>,
}

fn note(
    mut noted: ResMut<Noted>,
    mut events: MessageReader<VfxEvent>,
    mut sounds: MessageReader<Sfx>,
    mut treads: MessageReader<Tread>,
) {
    let landed = treads.read().filter(|tread| tread.what == Move::Land);
    noted.landed.extend(landed.map(|tread| tread.who));
    for event in events.read() {
        match *event {
            VfxEvent::Bits { bits, .. } => noted.bits.push(bits),
            VfxEvent::Bit { bits, pos, vel, .. } => noted.bit.push((bits, pos, vel)),
            _ => {}
        }
    }
    let rustles = sounds.read().copied();
    let rustles = rustles.filter(|sfx| matches!(sfx, Sfx::GrassHit | Sfx::GrassStep));
    noted.sounds.extend(rustles);
}

fn noted(app: &mut App) -> Noted {
    std::mem::take(&mut app.world_mut().resource_mut::<Noted>())
}

pub(super) fn plant(app: &mut App, doodads: &[Doodad]) {
    let mut images = Assets::<Image>::default();
    let decor = sheets().into_iter();
    let decor = decor.map(|sheet| (sheet, images.add(Image::default())));
    let sprites = DoodadSprites {
        decor: decor.collect(),
        ..default()
    };
    let blooded = sprites.decor.iter();
    let blooded = blooded.filter(|(sheet, _)| sheet.contains("blooded"));
    let blooded = blooded.map(|(_, image)| image.clone()).collect();
    let world = app.world_mut();
    world.insert_resource(Blooded(blooded));
    let grid = world.resource::<TerrainGrid>().clone();
    spawn_decor(&mut world.commands(), &sprites, &grid, doodads);
    world.flush();
}

/// Rambro at (48, 8) on a floor in the row 0 with grass in the columns.
fn field(is_city: bool, columns: impl IntoIterator<Item = i32>) -> App {
    let mut app = bro_app(0);
    app.world_mut().resource_mut::<TerrainGrid>().is_city = is_city;
    let variation = i32::from(is_city);
    let clumps = columns.into_iter().map(|x| doodad(GRASS, variation, x, 1));
    plant(&mut app, &clumps.collect::<Vec<_>>());
    app.init_resource::<Noted>();
    app.add_systems(
        Update,
        (
            (sway_grass, cut_grass)
                .chain()
                .after(crate::doodads::resolve_doodad_hits)
                .before(update_bullets),
            (stain_blocks, stain_grass, hide_in_grass, draw_grass, note)
                .chain()
                .after(update_bullets),
        ),
    );
    wait(&mut app, 0.1);
    app
}

fn meadow() -> App {
    field(false, MEADOW)
}

fn wait(app: &mut App, seconds: f32) {
    run_for(app, seconds, PlayerInput::default());
}

/// The backing and the blades from the left to the right of every clump, and the
/// clumps from the left to the right.
fn looks(app: &mut App) -> Vec<[Look; 5]> {
    let world = app.world_mut();
    let mut blades = world.query::<(&Blade, &Transform)>();
    let mut all: Vec<_> = blades
        .iter(world)
        .map(|(blade, hinge)| {
            let sprite = world.get::<Sprite>(blade.picture).unwrap();
            let place = world.get::<Transform>(blade.picture).unwrap();
            let shape = hinge.compute_affine() * place.compute_affine();
            let [foot, top] = [0.0, TILE].map(|y| shape.transform_point3(Vec3::Y * y));
            let stands = foot.truncate().distance(blade.at - Vec2::Y * TILE * 0.5);
            assert!(stands < 0.01, "the foot moves by {stands}");
            assert!((top.y - foot.y - TILE).abs() < 0.01, "{top} {foot}");
            let look = Look {
                left: sprite.rect.unwrap().min.x,
                lean: top.x - foot.x,
                tint: sprite.color.to_srgba().red,
                is_bloody: world.resource::<Blooded>().0.contains(&sprite.image),
            };
            (blade.at.x, blade.root.is_none(), look)
        })
        .collect();
    let clump = |x: f32| (x / TILE).round() as i32;
    all.sort_by(|a, b| {
        let [a, b] = [a, b].map(|&(x, is_blade, _)| (clump(x), is_blade, x));
        a.partial_cmp(&b).unwrap()
    });
    let looks: Vec<Look> = all.into_iter().map(|(.., look)| look).collect();
    looks.as_chunks().0.to_vec()
}

/// How far the tops of the blades of the first clump lean.
fn leans(app: &mut App) -> [f32; 4] {
    let [_, blades @ ..] = looks(app)[0];
    blades.map(|look| look.lean)
}

fn lefts(app: &mut App, clump: usize) -> [f32; 5] {
    looks(app)[clump].map(|look| look.left)
}

fn blast(app: &mut App, pos: Vec2, radius: f32, damage: i32) {
    app.world_mut().write_message(Explosion {
        pos,
        radius,
        damage,
        ..default()
    });
}

/// A shot of the bro `id` that flies for a frame.
fn shoot(app: &mut App, id: usize, pos: Vec2, vel: Vec2, damage: i32) {
    let mut def = bro_defs::by_id(id).unwrap().projectile;
    def.damage = damage;
    let shot = Bullet {
        vel,
        life: 0.01,
        anim_time: 0.0,
        def,
        pierce_left: 0,
        hit_cooldown: 0.0,
    };
    let at = Transform::from_translation(pos.extend(0.0));
    app.world_mut().spawn((shot, Sprite::default(), at));
    wait(app, FRAME * 3.0);
}

const RAMBRO: usize = 0;
const BRORACUS: usize = 2;
/// Between the blades at the height of a muzzle.
const HEART: Vec2 = Vec2::new(6.0 * TILE, TILE);

#[test]
fn every_clump_of_the_levels_stands_on_its_ground() {
    let levels = [
        (12, 16, Bits::DryGrassLeaf),
        (15, 12, Bits::GrassLeaf),
        (17, 15, Bits::GrassLeaf),
        (19, 16, Bits::GrassLeaf),
        (20, 3, Bits::DryGrassLeaf),
    ];
    for (mission, clumps, leaf) in levels {
        let level = crate::level::load_mission_level(&local_assets_dir(), mission);
        let mut app = bro_app(0);
        app.insert_resource(TerrainGrid::from_level(&level));
        let grass = level.doodads.into_iter().filter(|d| d.dtype == GRASS);
        plant(&mut app, &grass.collect::<Vec<_>>());
        let world = app.world_mut();
        let mut blades = world.query::<&Blade>();
        let leaves: Vec<Bits> = blades.iter(world).map(|blade| blade.leaf).collect();
        assert_eq!(leaves, vec![leaf; clumps * 5], "{mission}");
    }
}

/// `DoodadGrass.SetupGrass`: the end is where the ground ends, not the grass.
#[test]
fn grass_ends_where_its_ground_ends() {
    let mut app = bro_app(0);
    let world = app.world_mut();
    let floor = &mut world.resource_mut::<TerrainGrid>().cells[0];
    (floor[2], floor[7]) = (0, 0);
    let grass = [3, 4, 6, 10].map(|x| doodad(GRASS, 0, x, 1));
    plant(&mut app, &grass);
    let world = app.world_mut();
    let mut blades = world.query::<&Blade>();
    let mut backings: Vec<_> = blades
        .iter(world)
        .filter(|blade| blade.root.is_some())
        .map(|blade| (blade.at.x / TILE, blade.rect().min.x))
        .collect();
    backings.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let ends = [(3.0, 0.0), (4.0, 16.0), (6.0, 32.0), (10.0, 16.0)];
    assert_eq!(backings, ends);
}

/// `WobbleSprite.Update`: it swings 1.6 times a second, and each way back loses 0.6
/// of its speed.
#[test]
fn a_gust_bends_the_grass_and_dies_away() {
    let mut sway = Sway::default();
    sway.blow(400.0);
    let swing: Vec<f32> = (0..240)
        .map(|_| {
            sway.step(FRAME);
            sway.aside
        })
        .collect();
    let far = |frames: std::ops::Range<usize>| {
        let far = |far: f32, aside: &f32| if aside.abs() > far.abs() { *aside } else { far };
        swing[frames].iter().fold(0.0, far)
    };
    assert!((9.5..10.1).contains(&far(0..19)), "{}", far(0..19));
    assert!((-4.5..-3.0).contains(&far(19..38)), "{}", far(19..38));
    assert_eq!(swing[239], 0.0);
}

/// `WobbleSprite.UpdateWindXI`: 0.3 s must pass, or the grass must be slow.
#[test]
fn only_a_stronger_gust_turns_the_grass() {
    let mut sway = Sway::default();
    sway.blow(50.0);
    sway.step(FRAME);
    sway.blow(-100.0);
    assert!(sway.speed > 40.0, "it is too early: {}", sway.speed);
    for _ in 0..19 {
        sway.step(FRAME);
    }
    assert!(sway.speed.abs() > 15.0, "{}", sway.speed);
    let speed = sway.speed;
    sway.blow(speed * 0.5);
    assert_eq!(sway.speed, speed, "a weaker one");
    sway.blow(60.0);
    assert_eq!(sway.speed, 60.0);
    let mut sway = Sway::default();
    sway.blow(9.0);
    sway.blow(20.0);
    assert_eq!(sway.speed, 20.0, "a slow one");
}

/// `WavyGrassEffector`: the blades within 4 px, and the backing within 16.
#[test]
fn who_walks_through_the_grass_bends_it() {
    let mut app = meadow();
    place_hero(&mut app, Vec2::new(6.0 * TILE - 20.0, FLOOR));
    assert_eq!(leans(&mut app), [0.0; 4]);
    let mut most = [0.0_f32; 4];
    let run = hold(false, false, false, true);
    for _ in 0..30 {
        step_app(&mut app, run);
        let now = leans(&mut app);
        for (most, now) in most.iter_mut().zip(now) {
            *most = most.max(now);
        }
        let x = player_state(&mut app).0.x;
        for (blade, lean) in [-6.0, -2.0, 2.0, 6.0].into_iter().zip(now) {
            let is_ahead = x + 4.0 < 6.0 * TILE + blade;
            assert!(!is_ahead || lean == 0.0, "{blade} {lean} at {x}");
        }
    }
    let is_bent = |lean: &f32| (2.0..=4.1).contains(lean);
    assert!(most.iter().all(is_bent), "{most:?}");
    place_hero(&mut app, Vec2::new(20.0 * TILE, FLOOR));
    wait(&mut app, 4.0);
    assert_eq!(leans(&mut app), [0.0; 4]);
}

#[test]
fn enemies_bend_the_grass_and_those_above_it_do_not() {
    let brute = MookKind::AlienBrute;
    for (kind, height, is_bent) in [
        (MookKind::Regular, 0.0, true),
        (MookKind::Regular, 6.0, false),
        (MookKind::Regular, TILE, false),
        (brute, 0.0, true),
    ] {
        let mut app = meadow();
        let at = Vec2::new(6.0 * TILE - 2.0, FLOOR + height);
        let mook = spawn_mook(&mut app, at, 3);
        let mut e = app.world_mut().entity_mut(mook);
        e.get_mut::<Mook>().unwrap().vel.x = -60.0;
        e.get_mut::<MookExtra>().unwrap().kind = kind;
        e.get_mut::<Transform>().unwrap().translation.y += kind.frame_dims().2 - SPRITE_OFFSET_Y;
        wait(&mut app, 0.05);
        let [_, near, _, far] = leans(&mut app);
        assert_eq!(near < 0.0, is_bent, "{near}");
        assert_eq!(far, 0.0);
    }
}

/// `DamageableScenery.Knock`: one shot of three bends a blade, and then the blade
/// feels none for a while.
#[test]
fn shots_that_pass_near_the_grass_shake_it() {
    for (is_hero, height, is_near) in [(true, 28.0, true), (false, 28.0, true), (true, 36.0, false)]
    {
        let mut app = field(false, [6]);
        let (mut bent, mut felt) = (0, 0);
        for _ in 0..40 {
            let at = HEART + Vec2::Y * height;
            if is_hero {
                shoot(&mut app, RAMBRO, at, Vec2::new(-90.0, 0.0), 1);
            } else {
                let vel = Vec2::new(-90.0, 0.0);
                let shot = (EnemyBullet { vel, life: 0.01 }, Sprite::default());
                let shot = (shot, Transform::from_translation(at.extend(0.0)));
                let shot = app.world_mut().spawn(shot).id();
                wait(&mut app, FRAME);
                app.world_mut().despawn(shot);
                wait(&mut app, FRAME);
            }
            let [backing, blades @ ..] = looks(&mut app)[0];
            assert_eq!(backing.lean, 0.0);
            bent += blades
                .map(|look| look.lean)
                .into_iter()
                .filter(|lean| *lean < -0.5)
                .count();
            let world = app.world_mut();
            let mut blades = world.query::<&Blade>();
            let blades = blades.iter(world).filter(|blade| blade.root.is_none());
            for blade in blades {
                felt += 1;
                let is_deaf = (0.25..=0.63).contains(&blade.deaf);
                assert_eq!(is_deaf, is_near, "{}", blade.deaf);
            }
            wait(&mut app, 1.3);
        }
        assert_eq!(felt, 160);
        let some = if is_near { 30..80 } else { 0..1 };
        assert!(some.contains(&bent), "{is_hero} {height}: {bent}");
        assert_eq!(lefts(&mut app, 0), [16.0, 16.0, 20.0, 24.0, 28.0]);
    }
}

/// `DoodadDestroyable.Damage`: a blade has 5 points of health, and the backing 11.
#[test]
fn shots_cut_the_grass_blow_by_blow() {
    let mut app = field(false, [6, 7]);
    shoot(&mut app, RAMBRO, HEART, Vec2::new(100.0, 0.0), 1);
    // Hurt: the picture 64 px to the right, and three leaves of each blade. The
    // backing looks the same.
    assert_eq!(lefts(&mut app, 0), [16.0, 80.0, 84.0, 88.0, 92.0]);
    let seen = noted(&mut app);
    assert_eq!(seen.bits, [Bits::GrassLeaf; 5], "and one blade beside it");
    assert_eq!(seen.sounds, [Sfx::GrassHit]);
    assert_eq!(lefts(&mut app, 1), [16.0, 80.0, 20.0, 24.0, 28.0]);
    // `damageDelay` is 0.33 s.
    shoot(&mut app, RAMBRO, HEART, Vec2::new(100.0, 0.0), 20);
    assert_eq!(lefts(&mut app, 0), [16.0, 80.0, 84.0, 88.0, 92.0]);
    wait(&mut app, 0.35);
    shoot(&mut app, RAMBRO, HEART, Vec2::new(100.0, 0.0), 1);
    assert_eq!(lefts(&mut app, 0)[1], 80.0);
    noted(&mut app);
    wait(&mut app, 0.25);
    shoot(&mut app, RAMBRO, HEART, Vec2::new(100.0, 0.0), 5);
    assert_eq!(lefts(&mut app, 0), [16.0, 144.0, 148.0, 152.0, 156.0]);
    assert_eq!(noted(&mut app).bits, [Bits::GrassLeaf; 5]);
    // What is cut takes no more blows.
    wait(&mut app, 0.25);
    shoot(&mut app, RAMBRO, HEART, Vec2::new(100.0, 0.0), 20);
    assert_eq!(lefts(&mut app, 0), [144.0, 144.0, 148.0, 152.0, 156.0]);
    let last = noted(&mut app);
    assert!(last.bits.is_empty(), "{:?}", last.bits);
    assert_eq!(last.sounds, [Sfx::GrassHit]);
    wait(&mut app, 0.25);
    shoot(&mut app, RAMBRO, HEART - Vec2::X * 4.0, Vec2::ZERO, 20);
    assert!(noted(&mut app).sounds.is_empty());
}

/// `damageSoundCooldown` is 0.2 s, and `xForce` of the shot bends the grass.
#[test]
fn struck_grass_rustles_and_leans_away() {
    let mut app = field(false, [6]);
    for _ in 0..4 {
        shoot(&mut app, RAMBRO, HEART, Vec2::new(-90.0, 0.0), 1);
    }
    assert_eq!(noted(&mut app).sounds, [Sfx::GrassHit]);
    assert!(leans(&mut app).iter().all(|lean| *lean < -1.0));
}

/// `CreateLeavesOnDeath` is false for the dry grass of the City.
#[test]
fn dry_grass_has_no_leaves_to_lose() {
    let mut app = field(true, [6]);
    shoot(&mut app, RAMBRO, HEART, Vec2::new(100.0, 0.0), 20);
    assert_eq!(lefts(&mut app, 0)[1..], [144.0, 148.0, 152.0, 156.0]);
    app.world_mut().resource_mut::<TerrainGrid>().cells[0][6] = 0;
    wait(&mut app, 0.05);
    assert_eq!(noted(&mut app).bits, [Bits::DryGrass]);
}

/// `Map.ShakeTrees`: 128 px to the sides, and 48 px up and down. `Explosion` cuts
/// what it reaches.
#[test]
fn a_blast_bends_the_grass_away_from_it() {
    let mut app = field(false, [6, 12]);
    let from = Vec2::new(9.0 * TILE, TILE);
    blast(&mut app, from, 20.0, 15);
    wait(&mut app, 0.05);
    let [left, right] = looks(&mut app)[..] else {
        panic!("two clumps");
    };
    assert!(left.iter().all(|look| look.lean < -1.0), "{left:?}");
    assert!(right.iter().all(|look| look.lean > 1.0), "{right:?}");
    // It is four times as wide as a blade, and bends half as much.
    let ratio = left[0].lean / left[1].lean;
    assert!((ratio - 2.0).abs() < 0.01, "{ratio}");
    for (at, radius, is_shaken) in [
        (from + Vec2::Y * 50.0, 20.0, false),
        (from + Vec2::Y * 50.0, 40.0, true),
        (from + Vec2::X * 90.0, 20.0, false),
        (from + Vec2::X * 90.0, 40.0, true),
    ] {
        wait(&mut app, 4.0);
        blast(&mut app, at, radius, 0);
        wait(&mut app, 0.05);
        assert_eq!(leans(&mut app)[0] < -1.0, is_shaken, "{at} {radius}");
    }
    assert_eq!(lefts(&mut app, 0)[1], 16.0);
    blast(&mut app, HEART, 12.0, 15);
    wait(&mut app, 0.05);
    assert_eq!(lefts(&mut app, 0), [144.0, 144.0, 148.0, 152.0, 156.0]);
}

/// `DoodadDestroyable.Collapse` and `GrassGibHolder`.
#[test]
fn grass_goes_with_its_ground() {
    let mut app = field(false, [6, 9]);
    app.world_mut().resource_mut::<TerrainGrid>().cells[0][6] = 0;
    wait(&mut app, 0.05);
    assert_eq!(looks(&mut app).len(), 1);
    let world = app.world_mut();
    let mut pictures = world.query_filtered::<&Sprite, With<ChildOf>>();
    assert_eq!(pictures.iter(world).count(), 5);
    // `CreateLeafBurstDeath`, and `CreateLeafBurstDamaged` after it.
    let bits = noted(&mut app).bits;
    let of = |kind| bits.iter().filter(|&&bits| bits == kind).count();
    assert_eq!((of(Bits::Grass), of(Bits::GrassLeaf)), (1, 8));
}

fn soak(app: &mut App, cell: (i32, i32), side: Side, kind: MookKind, drop: Option<f32>) {
    app.world_mut().write_message(VfxEvent::StainBlock {
        cell,
        side,
        kind,
        fully: false,
        drop,
    });
    wait(app, 0.05);
}

fn bloody(app: &mut App) -> Vec<[bool; 5]> {
    let clumps = looks(app).into_iter();
    clumps
        .map(|clump| clump.map(|look| look.is_bloody))
        .collect()
}

/// `Block.CreateDecal`: any red blood on the block is on the backing, and a drop on
/// the blade that it hits (`onlyBloodyFromGround`).
#[test]
fn blood_on_the_ground_is_on_the_grass() {
    let mut app = field(false, [6, 8]);
    app.world_mut().resource_mut::<TerrainGrid>().cells[0][7] = 0;
    wait(&mut app, 0.05);
    let clean = [false; 5];
    soak(
        &mut app,
        (6, 0),
        Side::Top,
        MookKind::AlienBrute,
        Some(6.0 * TILE),
    );
    assert_eq!(bloody(&mut app), [clean, clean]);
    soak(&mut app, (6, 0), Side::Right, MookKind::Regular, None);
    let on_backing = [true, false, false, false, false];
    assert_eq!(bloody(&mut app), [on_backing, clean]);
    let drop = Some(6.0 * TILE + 3.0);
    soak(&mut app, (6, 4), Side::Top, MookKind::Regular, drop);
    assert_eq!(bloody(&mut app), [on_backing, clean], "a block above it");
    soak(&mut app, (6, 0), Side::Top, MookKind::Regular, drop);
    let on_blade = [true, false, false, true, false];
    assert_eq!(bloody(&mut app), [on_blade, clean]);
}

/// `EffectsController.CreateBloodParticles` over the third blade.
#[test]
fn a_drop_that_falls_on_a_blade_colours_it() {
    let mut app = field(false, [6]);
    app.init_resource::<VfxSprites>();
    app.init_resource::<DoodadSprites>();
    app.add_systems(Update, (spawn_gore, fly_drops).chain().before(stain_blocks));
    app.world_mut().write_message(VfxEvent::Blood {
        kind: MookKind::Regular,
        pos: Vec2::new(6.0 * TILE + 2.0, FLOOR + 20.0),
        count: 0,
        force: 0.0,
        vel: Vec2::new(0.0, -200.0),
    });
    wait(&mut app, 0.3);
    assert_eq!(bloody(&mut app), [[true, false, false, true, false]]);
}

/// `RunBurnLogic`: the backing takes the fire that it has got after 8 s.
#[test]
fn fire_darkens_the_grass_and_burns_it_down() {
    let mut app = field(false, [6]);
    burn_things(&mut app);
    // One flame strikes as long as it is in the grass.
    shoot(&mut app, BRORACUS, HEART, Vec2::new(60.0, 0.0), 1);
    let scorched = looks(&mut app)[0];
    // `scorchDamage` is 0.1 for each flame.
    let is_dark = |look: &Look| (0.5..0.95).contains(&look.tint);
    assert!(scorched.iter().all(is_dark), "{scorched:?}");
    let burns = |app: &App, mook| app.world().get::<MookExtra>(mook).unwrap().burning > 0.0;
    let at = Vec2::new(6.0 * TILE + 8.0, FLOOR);
    let mook = spawn_mook(&mut app, at, 3);
    assert_eq!(flames(&mut app, 0.4), [6].into());
    assert!(burns(&app, mook));
    wait(&mut app, 6.5);
    assert_eq!(flames(&mut app, 0.4), [6].into());
    assert_eq!(lefts(&mut app, 0)[0], 16.0);
    // It burns on until the fire is too strong for it.
    wait(&mut app, 24.0);
    assert_eq!(lefts(&mut app, 0)[0], 144.0);
    assert_eq!(flames(&mut app, 0.4), [].into());
}

fn burn_things(app: &mut App) {
    let fires = (burn_blocks, burn_units).chain();
    app.add_systems(Update, fires.after(update_bullets));
}

/// `BurnBlocksAround` after 1 s.
#[test]
fn burning_grass_lights_the_wood_beside_it() {
    let mut app = field(false, [6]);
    burn_things(&mut app);
    app.world_mut().resource_mut::<TerrainGrid>().cells[1][7] = CRATE;
    shoot(&mut app, BRORACUS, HEART, Vec2::ZERO, 1);
    assert_eq!(flames(&mut app, 0.8), [6].into());
    assert_eq!(flames(&mut app, 0.6), [6, 7].into());
}

/// `BurnUnitsAround_Local` of 4 px every 0.25 s.
#[test]
fn burning_grass_burns_those_who_stand_in_it() {
    for (dx, burns) in [(0.0, true), (11.0, true), (-14.0, false)] {
        let mut app = field(false, [6]);
        burn_things(&mut app);
        shoot(&mut app, BRORACUS, HEART, Vec2::ZERO, 1);
        let feet = Vec2::new(6.0 * TILE + dx, FLOOR);
        let mook = spawn_mook(&mut app, feet, 3);
        app.world_mut().get_mut::<Mook>(mook).unwrap().stun = 9.0;
        let is_burning = |app: &App| app.world().get::<MookExtra>(mook).unwrap().burning > 0.0;
        wait(&mut app, 0.1);
        assert!(!is_burning(&app), "{dx}");
        wait(&mut app, 0.3);
        assert_eq!(is_burning(&app), burns, "{dx}");
    }
}

/// `BurnCollapsePoint`.
#[test]
fn a_great_fire_cuts_the_grass_at_once() {
    let mut app = field(false, [6]);
    for _ in 0..40 {
        shoot(&mut app, BRORACUS, HEART, Vec2::ZERO, 1);
    }
    let [backing, blades @ ..] = looks(&mut app)[0];
    assert_eq!((backing.left, backing.tint), (144.0, 0.2));
    assert!(blades.iter().all(|look| look.tint == 0.2), "{blades:?}");
    // Scorched grass leaves nothing (`DropGibs`).
    noted(&mut app);
    app.world_mut().resource_mut::<TerrainGrid>().cells[0][6] = 0;
    wait(&mut app, 0.05);
    assert_eq!(noted(&mut app).bits, [Bits::GrassLeaf; 4]);
}

fn hides(app: &App) -> bool {
    app.world().resource::<ActiveSpecialBuffs>().hides_player()
}

/// `TestVanDammeAnim.IsInStealthMode`.
#[test]
fn a_hero_who_ducks_in_the_grass_is_hidden() {
    let mut app = meadow();
    place_hero(&mut app, WITHIN);
    wait(&mut app, 0.1);
    assert!(!hides(&app), "he stands");
    run_for(&mut app, 0.1, duck());
    assert!(hides(&app));
    run_for(&mut app, 0.1, hold(false, true, false, true));
    assert!(!hides(&app), "he moves");
    run_for(&mut app, 0.5, duck());
    assert!(hides(&app));
    wait(&mut app, 0.1);
    assert!(!hides(&app), "he stands up");
    // The one leg in the grass, and the other not.
    for x in [5.5 * TILE + 2.0, 9.5 * TILE - 2.0] {
        place_hero(&mut app, Vec2::new(x, FLOOR));
        run_for(&mut app, 0.2, duck());
        assert!(!hides(&app), "{x}");
    }
}

#[test]
fn hurt_grass_hides_nobody_and_a_pool_does() {
    let mut app = meadow();
    for x in [7.0, 8.0] {
        shoot(&mut app, RAMBRO, Vec2::new(x, 1.0) * TILE, Vec2::ZERO, 1);
        wait(&mut app, 0.4);
    }
    // The backings are whole for the eye, but not for the enemies.
    assert_eq!(lefts(&mut app, 1), [16.0, 80.0, 84.0, 88.0, 92.0]);
    place_hero(&mut app, WITHIN);
    run_for(&mut app, 0.2, duck());
    assert!(!hides(&app));
    let mut app = field(false, []);
    let sprites = DoodadSprites::default();
    let world = app.world_mut();
    let fluid = Fluid::Sewage { is_littered: false };
    for col in 7..=8 {
        let at = Vec2::new(col as f32, 1.0) * TILE;
        fill_pit(&mut world.commands(), &sprites, at, fluid);
    }
    world.flush();
    place_hero(&mut app, WITHIN);
    run_for(&mut app, 0.2, duck());
    assert!(hides(&app));
}

/// `Map.ForgetPlayer` and `PushGrassAway`, once each time that he ducks.
#[test]
fn the_enemies_lose_a_hero_who_ducks_and_the_grass_parts() {
    let mut app = meadow();
    place_hero(&mut app, WITHIN);
    wait(&mut app, 0.1);
    noted(&mut app);
    let mut pulses = vec![];
    for frame in 0..30 {
        step_app(&mut app, duck());
        let buffs = app.world().resource::<ActiveSpecialBuffs>();
        if buffs.has_just_hid {
            pulses.push(frame);
        }
        if frame == 3 {
            // The blocks below X - 9, X - 4, X + 4 and X + 9; the blades at most
            // 20 px away.
            let looks = looks(&mut app);
            let side = |look: Look| look.lean.signum() as i32 * i32::from(look.lean != 0.0);
            assert_eq!(looks[0].map(side), [0; 5]);
            assert_eq!(looks[1].map(side), [-1; 5]);
            assert_eq!(looks[2].map(side), [1; 5]);
        }
    }
    assert_eq!(pulses.len(), 1, "{pulses:?}");
    let seen = noted(&mut app);
    assert_eq!(seen.sounds, [Sfx::GrassStep]);
    assert_eq!(seen.bit.len(), 10);
    for (bits, at, vel) in seen.bit {
        assert_eq!(bits, Bits::GrassLeaf);
        let is_away = (at.x > WITHIN.x) == (vel.x > 0.0) || vel.x.abs() < 8.0;
        assert!(is_away && (8.0..=48.0).contains(&vel.y), "{at} {vel}");
    }
}

/// `Mook.ForgetPlayer`: he does not shoot at once.
#[test]
fn an_enemy_who_loses_the_hero_holds_his_fire() {
    for (col, wait_time) in [(7.5, 1.0..1.3), (12.0, 0.0..0.3)] {
        let mut app = meadow();
        app.init_resource::<DoodadSprites>();
        app.add_systems(Update, update_mooks.before(sway_grass));
        place_hero(&mut app, Vec2::new(col * TILE, FLOOR));
        wait(&mut app, 0.1);
        let at = Vec2::new(col * TILE + 60.0, FLOOR);
        let mook = spawn_mook(&mut app, at, 3);
        app.world_mut().get_mut::<Mook>(mook).unwrap().fire_timer = 0.3;
        run_for(&mut app, FRAME * 3.0, duck());
        let left = app.world().get::<Mook>(mook).unwrap().fire_timer;
        assert!(wait_time.contains(&left), "{col}: {left}");
    }
}

/// The blocks beside him count, too (X - 9 and X + 9), and what is not whole has no leaf
/// to lose. A blade feels him at most five times its width away.
#[test]
fn the_grass_parts_beside_a_hero() {
    let mut app = meadow();
    for x in [6.0, 7.0] {
        shoot(&mut app, RAMBRO, Vec2::new(x, 1.0) * TILE, Vec2::ZERO, 1);
        wait(&mut app, 0.4);
    }
    place_hero(&mut app, Vec2::new(8.0 * TILE, FLOOR));
    wait(&mut app, 2.0);
    noted(&mut app);
    run_for(&mut app, FRAME * 3.0, duck());
    let looks = looks(&mut app);
    let side = |look: Look| look.lean.signum() as i32 * i32::from(look.lean != 0.0);
    // The first blade of the clump 8 is hurt by the shot at the clump 7.
    assert_eq!(looks[1].map(side), [0; 5], "hurt");
    assert_eq!(looks[2].map(side), [0, 0, -1, 1, 1]);
    assert_eq!(looks[3].map(side), [1, 1, 1, 1, 0]);
    assert_eq!(noted(&mut app).bit.len(), 3 + 5);
}

/// `Shrapnel.seeSawFalling` and `deathOnBounce`: one of the small leaves and two of the
/// others.
#[test]
fn the_leaves_of_the_grass_sail_down() {
    for bits in [Bits::GrassLeaf, Bits::DryGrassLeaf] {
        let mut app = field(false, []);
        app.init_resource::<VfxSprites>();
        app.add_systems(Update, spawn_vfx);
        app.world_mut().write_message(VfxEvent::Bits {
            bits,
            pos: HEART,
            spread: 2.0,
            force: 50.0,
            vel: Vec2::ZERO,
        });
        step_app(&mut app, PlayerInput::default());
        let world = app.world_mut();
        let mut leaves = world.query::<(&Sprite, &DebrisParticle, Has<Leaf>)>();
        let mut leaves: Vec<_> = leaves
            .iter(world)
            .map(|(leaf, falls, sails)| (leaf.rect.unwrap().width(), falls.bounce, sails))
            .collect();
        leaves.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let [small, large] = [2.0, 3.0].map(|width| (width, 0.0, true));
        assert_eq!(leaves, [small, large, large], "{bits:?}");
    }
}

/// `TestVanDammeAnim.Land`: only a fall faster than 100 px/s counts.
#[test]
fn a_hero_who_lands_in_the_grass_parts_it() {
    for (speed, is_parted) in [(300.0, true), (80.0, false)] {
        let mut app = meadow();
        place_hero(&mut app, WITHIN);
        noted(&mut app);
        land(&mut app, speed, PlayerInput::default());
        step_app(&mut app, PlayerInput::default());
        let seen = noted(&mut app);
        assert_eq!(seen.bit.len(), if is_parted { 10 } else { 0 });
        assert_eq!(seen.sounds.len(), usize::from(is_parted));
        assert_eq!(seen.landed, []);
    }
}

/// `GetGroundHeightGround`: no tag below him has a sound.
#[test]
fn a_pool_softens_a_landing() {
    for (cols, landed) in [(7..=8, vec![]), (0..=0, vec![Walker::Hero(PlayerSlot::P1)])] {
        let mut app = field(false, []);
        let world = app.world_mut();
        for col in cols {
            let at = Vec2::new(col as f32, 1.0) * TILE;
            let fluid = Fluid::Sewage { is_littered: false };
            fill_pit(&mut world.commands(), &DoodadSprites::default(), at, fluid);
        }
        world.flush();
        place_hero(&mut app, WITHIN);
        noted(&mut app);
        land(&mut app, 300.0, PlayerInput::default());
        step_app(&mut app, PlayerInput::default());
        assert_eq!(noted(&mut app).landed, landed);
    }
}

/// `PlayLongGrassSound`: the others only rustle.
#[test]
fn an_enemy_who_lands_in_the_grass_only_rustles() {
    for (col, height, sounds) in [(7, 40.0, 1), (12, 40.0, 0), (7, 3.0, 0)] {
        let mut app = meadow();
        app.init_resource::<DoodadSprites>();
        app.add_systems(Update, update_mooks.before(sway_grass));
        let feet = Vec2::new(col as f32 * TILE, FLOOR + height);
        let mook = spawn_mook(&mut app, feet, 3);
        let mut e = app.world_mut().entity_mut(mook);
        let mut mook = e.get_mut::<Mook>().unwrap();
        (mook.grounded, mook.stun) = (false, 9.0);
        wait(&mut app, 0.6);
        let seen = noted(&mut app);
        assert_eq!(seen.sounds.len(), sounds, "{col} {height}");
        assert!(seen.bit.is_empty());
        let is_on_earth = col == 12;
        assert_eq!(seen.landed.len(), usize::from(is_on_earth), "{height}");
    }
}

/// `longGrassDelay` is 0.15 s.
#[test]
fn steps_in_the_grass_rustle() {
    let run = hold(false, false, false, true);
    let mut app = field(false, 6..=20);
    place_hero(&mut app, Vec2::new(6.0 * TILE, FLOOR));
    run_for(&mut app, 1.0, run);
    let sounds = noted(&mut app).sounds.len();
    assert!((3..=7).contains(&sounds), "{sounds}");
    let mut app = field(false, []);
    run_for(&mut app, 1.0, run);
    assert!(noted(&mut app).sounds.is_empty());
}

#[test]
fn a_melee_strikes_the_grass() {
    let furnish = || {
        let mut app = field(false, [6]);
        noted(&mut app);
        app
    };
    assert_melee_strikes(furnish, HEART, Vec2::new(2.0, 8.0), |app| {
        noted(app).sounds == [Sfx::GrassHit]
    });
}
