//! Everything that leaves a fire on the ground (`SetAlight_Local`, `BurnGround_Local`,
//! and `DamageType.Fire`).

use super::blast_throws::{
    Blow, barrel, bomb, bomber, flying_tank, missile, put, satchel, shot, shot_of, sticky_grenade,
    toy_car, turkey,
};
use super::block_fires::{BRIDGE, CRATE, Cell, EARTH, flames, grid, hp, yard};
use super::climbers::{alien as enemy, at, idle};
use super::soldiers::extra;
use super::*;
use crate::doodads::{
    Mook, MookExtra, MookKind, apply_explosions, update_enemy_bullets, update_propane_rockets,
};
use crate::enemies::update_rockets;
use crate::fireballs::{FireKind, fly_fireballs, throw};
use crate::player::bros::flame_wall::{
    FlameWallParams, HELL_WALL, LIFTOFF_WALL_SMALL, RIPBRO_WALL, WallDir, spawn_flame_wall,
};
use crate::player::bros::spawn_strike;
use crate::player::bros::the_brode::EXPLODING_HEART;
use crate::player::specials::DelayExplosion;

const OIL: usize = 1;
const RED: usize = 0;

/// A yard where everything goes off.
fn site(blocks: &[(Cell, u8)]) -> App {
    let mut app = yard(blocks);
    let fly = (
        update_propane_rockets,
        update_rockets,
        fly_fireballs,
        update_enemy_bullets,
    );
    let fly = fly.chain().after(update_bullets).before(apply_explosions);
    app.add_systems(Update, fly);
    app
}

/// A block far above the ground, and a place `gap` px to the right of it.
fn beside(block: u8, gap: f32) -> (App, Vec2) {
    let place = Vec2::new(20.5 * TILE + gap, 5.0 * TILE);
    (site(&[((20, 5), block)]), place)
}

/// Whether the block of [`beside`] burns once the flames of the blast are gone.
fn is_alight(app: &mut App) -> bool {
    run_for(app, 0.1, idle());
    flames(app, 0.4).contains(&20)
}

/// `damageType` of the prefabs in `DamageGround`.
#[test]
fn a_fiery_blast_lights_the_wood_that_another_one_breaks() {
    let cases: [(&str, Blow, bool); 9] = [
        ("oil", barrel(OIL), true),
        ("red barrel", barrel(RED), false),
        ("flying tank", Box::new(flying_tank), true),
        ("satchel", satchel("SachelPack", 28.0), true),
        ("small satchel", satchel("SachelPackSmall", 20.0), true),
        ("sticky grenade", Box::new(sticky_grenade), false),
        ("bomb", Box::new(bomb), true),
        ("turkey", Box::new(turkey), false),
        ("noisy cricket", shot("NoisyCricket", 28.0, 0.1), false),
    ];
    for (name, blow, is_fiery) in cases {
        for (block, burns) in [(BRIDGE, is_fiery), (EARTH, false)] {
            let (mut app, place) = beside(block, 7.5);
            blow(&mut app, place);
            let is_burning = is_alight(&mut app);
            assert_eq!(is_burning, burns, "{name} {block}");
            let left = grid(&app).cells[5][20];
            assert_eq!(left == block, burns, "{name} {block}");
        }
    }
}

/// `setGroundAlight` of `BurnUnitsAround`: `range / 1.5`.
#[test]
fn blasts_light_the_wood_farther_away() {
    let cases: [(&str, Blow, f32); 12] = [
        ("oil", barrel(OIL), 88.0),
        ("pipe", barrel(PIPE_BLAST), 20.0),
        ("egg", barrel(crate::eggs::BLAST), 64.0),
        ("noisy cricket", shot("NoisyCricket", 28.0, 0.1), 39.2),
        ("satchel", satchel("SachelPack", 28.0), 30.8),
        ("small satchel", satchel("SachelPackSmall", 20.0), 22.0),
        ("sticky grenade", Box::new(sticky_grenade), 44.0),
        ("turkey", Box::new(turkey), 80.0),
        ("toy car", Box::new(toy_car), 50.0),
        ("bomber", Box::new(bomber), 70.0),
        ("jetpack", Box::new(jetpack), 64.8),
        ("heart", Box::new(heart), 64.0),
    ];
    for (name, blow, range) in cases {
        for (block, off, burns) in [
            (CRATE, -1.0, true),
            (CRATE, 1.0, false),
            (EARTH, -1.0, false),
        ] {
            let (mut app, place) = beside(block, range / 1.5 + off);
            blow(&mut app, place);
            let is_burning = is_alight(&mut app);
            assert_eq!(is_burning, burns, "{name} {block} {off}");
        }
    }
}

fn jetpack(app: &mut App, place: Vec2) {
    enemy(app, MookKind::Jetpack, place, false);
    let commands = &mut app.world_mut().commands();
    let half = Vec2::splat(4.0);
    spawn_strike(commands, "", place + Vec2::Y * 8.0, half, 99, 1, Vec2::ZERO);
}

/// Of the victim of The Brode.
fn heart(app: &mut App, place: Vec2) {
    let heart = DelayExplosion {
        timer: 0.0,
        ..EXPLODING_HEART
    };
    put(app, heart, place);
}

fn soldier(app: &mut App, kind: MookKind, place: Vec2, hp: i32) -> Entity {
    let unit = enemy(app, kind, place, false);
    let mut unit = app.world_mut().entity_mut(unit);
    unit.get_mut::<Mook>().unwrap().stun = 9.0;
    unit.get_mut::<MookExtra>().unwrap().hp = hp;
    unit.id()
}

fn is_alive(app: &App, unit: Entity) -> bool {
    app.world().get::<Mook>(unit).is_some_and(|mook| mook.alive)
}

/// `DamageType.Fire` of `ExplodeUnits`, twice: 12 points, and 1.
#[test]
fn burning_fuel_sets_the_soldiers_alight() {
    let cases: [(&str, Blow, bool); 4] = [
        ("oil", barrel(OIL), true),
        ("flying tank", Box::new(flying_tank), true),
        ("red barrel", barrel(RED), false),
        // Its fire is only for the ground.
        ("satchel", satchel("SachelPack", 28.0), false),
    ];
    for (name, blow, is_fiery) in cases {
        let mut app = site(&[]);
        let place = at(20, 1);
        let unit = soldier(&mut app, MookKind::Regular, place + Vec2::X * 12.0, 3);
        blow(&mut app, place + Vec2::Y * 8.0);
        run_for(&mut app, 0.1, idle());
        assert_eq!(is_alive(&app, unit), is_fiery, "{name}");
        if is_fiery {
            let ex = extra(&app, unit);
            assert!(ex.burning > 0.0 && ex.panic_dir > 0.0, "{name}");
            assert_eq!(ex.burn_damage, 13, "{name}");
            run_for(&mut app, 1.0, idle());
            assert!(!is_alive(&app, unit), "{name}");
        }
    }
}

/// `burnDamage <= health * 5` in `Mook.Damage`.
#[test]
fn burning_fuel_kills_the_weak_at_once() {
    for (hp, lives) in [(3, true), (2, false)] {
        let mut app = site(&[]);
        let unit = soldier(&mut app, MookKind::Regular, at(20, 1), hp);
        barrel(OIL)(&mut app, at(21, 1));
        run_for(&mut app, 0.1, idle());
        assert_eq!(is_alive(&app, unit), lives, "{hp}");
    }
}

/// Between `killRange` and `range` it throws them and does 0 points.
#[test]
fn burning_fuel_scares_those_farther_away() {
    for (dx, burns) in [(48.0, true), (54.0, false)] {
        let mut app = site(&[]);
        let place = at(20, 1);
        let unit = soldier(&mut app, MookKind::Regular, place + Vec2::X * dx, 3);
        barrel(OIL)(&mut app, place + Vec2::Y * 14.0);
        run_for(&mut app, 0.05, idle());
        let ex = extra(&app, unit);
        assert_eq!(ex.burning > 0.0, burns, "{dx}");
        let mook = app.world().get::<Mook>(unit).unwrap();
        assert_eq!(mook.vel.y > 100.0, burns, "{dx}");
    }
}

/// `MookRiotShield.Damage` by fire.
#[test]
fn a_shield_keeps_the_fire_of_fuel_off() {
    for (facing, burns) in [(-1.0, false), (1.0, true)] {
        let mut app = site(&[]);
        let place = at(20, 1);
        let unit = soldier(&mut app, MookKind::RiotShield, place + Vec2::X * 20.0, 3);
        app.world_mut().get_mut::<Mook>(unit).unwrap().facing = facing;
        app.world_mut()
            .get_mut::<MookExtra>(unit)
            .unwrap()
            .has_shield = true;
        barrel(OIL)(&mut app, place + Vec2::Y * 8.0);
        run_for(&mut app, 0.05, idle());
        let ex = extra(&app, unit);
        assert_eq!(
            (ex.burning > 0.0, ex.has_shield),
            (burns, !burns),
            "{facing}"
        );
        assert_eq!(ex.fire_on_shield, 13, "{facing}");
    }
}

/// Without the four flames that fly out of it.
fn molotov(app: &mut App, place: Vec2) {
    let def = bro_defs::by_id(32).unwrap().special;
    put(app, grenade(def, 0.0), place);
    step_app(app, idle());
    let world = app.world_mut();
    let mut flames = world.query_filtered::<Entity, With<MolotovFire>>();
    let flames: Vec<Entity> = flames.iter(world).collect();
    assert_eq!(flames.len(), 4);
    for flame in flames {
        world.despawn(flame);
    }
}

fn grenade(def: bro_defs::SpecialDef, life: f32) -> Grenade {
    Grenade {
        vel: Vec2::ZERO,
        life,
        spin: 0.0,
        def,
        stuck: false,
    }
}

/// One of the four that falls down from here.
fn flame_of_molotov(app: &mut App, place: Vec2, life: f32) -> Entity {
    let def = bro_defs::SpecialDef {
        class: "GrenadeMolotovFire",
        damage: 1,
        range: 48.0,
        ..bro_defs::by_id(32).unwrap().special
    };
    put(app, (grenade(def, life), MolotovFire::default()), place)
}

fn air_strike(app: &mut App, place: Vec2) {
    let rocket = BombardmentRocket {
        smoke_counter: 0.0,
        color_slot: 0,
    };
    put(
        app,
        (shot_of("RocketBombardment", 28.0, 1.0), rocket),
        place,
    );
}

/// `BurnGround_Local`: the rays go up to 64, 15, 35, and 42 px from the middle of the
/// cell, and stop at the first block.
#[test]
fn some_fires_burn_the_earth_too() {
    let cases: [(&str, Blow, &[usize]); 4] = [
        ("molotov", Box::new(molotov), &[1, 2, 3, 4]),
        (
            "its flame",
            Box::new(|app, place| {
                flame_of_molotov(app, place, 0.0);
            }),
            &[1],
        ),
        ("air strike", Box::new(air_strike), &[1, 2]),
        ("shell", missile(0, true), &[1, 2, 3]),
    ];
    for (name, blow, burning) in cases {
        let mut burnt = vec![];
        for cells in 1..=5 {
            let col = 20 + cells;
            let mut app = site(&[((col, 5), EARTH)]);
            *hp(&mut app, (col, 5)) = 999;
            blow(&mut app, Vec2::new(20.0, 5.0) * TILE);
            run_for(&mut app, 0.1, idle());
            if flames(&mut app, 0.4).contains(&col) {
                burnt.push(cells);
            }
        }
        assert_eq!(burnt, burning, "{name}");
    }
}

/// `ForceBurn` of blocks that are not `flamable`.
#[test]
fn a_molotov_leaves_the_earth_whole() {
    let mut app = site(&[]);
    molotov(&mut app, at(20, 1));
    run_for(&mut app, 0.2, idle());
    let burning: Vec<usize> = flames(&mut app, 0.3).into_iter().collect();
    assert_eq!(burning, [18, 19, 20, 21, 22]);
    run_for(&mut app, 11.0, idle());
    assert!(flames(&mut app, 0.3).is_empty());
    assert!(grid(&app).cells[0].iter().all(|&raw| raw == EARTH));
}

/// `BurnLargeObjects` of `GrenadeMolotovFire.Update`: 7 px around it.
#[test]
fn the_flames_of_a_molotov_light_what_they_pass() {
    for (gap, burns) in [(6.5, true), (7.5, false)] {
        let (mut app, place) = beside(CRATE, gap);
        let flame = flame_of_molotov(&mut app, place, 9.0);
        run_for(&mut app, 0.15, idle());
        app.world_mut().despawn(flame);
        assert_eq!(is_alight(&mut app), burns, "{gap}");
    }
}

/// By 4 points with every fourth flame, and by 2 with every other even one.
#[test]
fn the_flames_of_a_molotov_wear_the_earth_that_they_pass() {
    let (mut app, place) = beside(EARTH, 6.5);
    *hp(&mut app, (20, 5)) = 999;
    flame_of_molotov(&mut app, place + Vec2::Y * 6.0, 9.0);
    run_for(&mut app, 0.15, idle());
    assert_eq!(*hp(&mut app, (20, 5)), 999 - 2 - 4 - 2);
}

/// `HitLivingUnits(1, Fire, 16)` with every fourth flame, 60 in a second.
#[test]
fn the_flames_of_a_molotov_burn_those_whom_they_pass() {
    for (dx, burns) in [(20.0, true), (28.0, false)] {
        let mut app = site(&[]);
        let unit = soldier(&mut app, MookKind::Regular, at(20, 1), 99);
        let place = at(20, 1) + Vec2::new(dx, 16.0);
        let flame = flame_of_molotov(&mut app, place, 9.0);
        run_for(&mut app, 0.15, idle());
        app.world_mut().despawn(flame);
        let ex = extra(&app, unit);
        assert_eq!(ex.burning > 0.0, burns, "{dx}");
        assert_eq!(ex.burn_damage, i32::from(burns), "{dx}");
    }
}

/// `HitUnits(1, Fire, range * 1.2)`.
#[test]
fn an_air_strike_sets_the_soldiers_alight() {
    for (dx, burns) in [(41.0, true), (44.0, false)] {
        let mut app = site(&[]);
        let unit = soldier(&mut app, MookKind::Regular, at(20, 1), 99);
        air_strike(&mut app, at(20, 1) + Vec2::new(dx, 8.0));
        run_for(&mut app, 0.05, idle());
        assert_eq!(extra(&app, unit).burning > 0.0, burns, "{dx}");
    }
}

/// It ends in the ground: `BurnGround_Local` burns the blocks beside that one, and
/// `setGroundAlight` the crate behind the earth.
#[test]
fn a_ball_of_satan_burns_the_ground_where_it_ends() {
    let mut app = site(&[((21, 1), EARTH), ((22, 1), CRATE), ((17, 1), CRATE)]);
    let (from, vel) = (Vec2::new(20.0 * TILE, 40.0), Vec2::new(0.0, -170.0));
    let commands = &mut app.world_mut().commands();
    throw(commands, None, FireKind::Flame, from, vel);
    run_for(&mut app, 0.5, idle());
    let burning: Vec<usize> = flames(&mut app, 0.4).into_iter().collect();
    assert_eq!(burning, [19, 21, 22]);
}

fn flood(app: &mut App, bro: usize, params: &'static FlameWallParams, from: Cell, dir: WallDir) {
    app.insert_resource(ActiveBroDef(*bro_defs::by_id(bro).unwrap()));
    let from = Vec2::new(from.0 as f32, from.1 as f32) * TILE;
    let commands = &mut app.world_mut().commands();
    spawn_flame_wall(commands, params, PlayerSlot::P1, from, dir);
}

/// `burnGround`: `BurnLargeObjects` with 5 points at the lower left corner of every cell
/// that the flames come from.
#[test]
fn the_wall_of_ripbro_takes_the_top_of_the_earth() {
    let cases: [(_, usize, &[usize]); 3] = [
        (
            &RIPBRO_WALL,
            18,
            &[9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23],
        ),
        (&HELL_WALL, 18, &[]),
        (&LIFTOFF_WALL_SMALL, 25, &[]),
    ];
    for (params, bro, gone) in cases {
        let earth: Vec<_> = (0..40).map(|x| ((x, 1), EARTH)).collect();
        let mut app = site(&earth);
        flood(&mut app, bro, params, (10, 2), WallDir::Right);
        run_for(&mut app, 3.0, idle());
        let rows = &grid(&app).cells;
        let dug: Vec<usize> = (0..40).filter(|&x| rows[1][x] == 0).collect();
        assert_eq!(dug, gone, "{bro} {}", params.total);
        assert!(rows[0].iter().all(|&raw| raw == EARTH));
    }
}

/// `burnBlocksInPath`: whichever block of the next column stops the flames, it is the one
/// above and to the right of them that burns.
#[test]
fn the_wall_of_a_brute_burns_a_block_in_its_way() {
    for (from, dir, left) in [
        (9, WallDir::Right, [5, 1, 1, 5]),
        (19, WallDir::Left, [5, 5, 5, 5]),
    ] {
        let pillar = [1, 2, 3, 4].map(|y| ((14, y), EARTH));
        let mut app = site(&pillar);
        flood(&mut app, 18, &HELL_WALL, (from, 1), dir);
        run_for(&mut app, 1.0, idle());
        let health = [1, 2, 3, 4].map(|y| *hp(&mut app, (14, y)));
        assert_eq!(health, left, "{dir:?}");
        let burns = flames(&mut app, 0.5).contains(&14);
        assert_eq!(burns, dir == WallDir::Right, "{dir:?}");
    }
}

/// `FlashBangExplosion.burnGround`: `BurnBlocksAround`, seldom by force.
#[test]
fn the_wave_of_broracus_lights_the_wood_along_its_way() {
    let mut app = site(&[((24, 1), CRATE)]);
    let wave = FlameWaveCloud::new(at(20, 1), grid(&app));
    app.world_mut().spawn(wave);
    run_for(&mut app, 3.0, idle());
    assert_eq!(super::barrels::count::<FlameWaveCloud>(&mut app), 0);
    let burning = flames(&mut app, 0.3);
    assert!(burning.contains(&24), "{burning:?}");
    let earth = burning.iter().filter(|&&x| x != 24).count();
    assert!((1..=6).contains(&earth), "{burning:?}");
    assert!(grid(&app).cells[0].iter().all(|&raw| raw == EARTH));
}

/// `ProjectileApplyDamageToBlock` with `DamageType.Fire`.
#[test]
fn flaming_shots_light_the_wood_and_wear_the_earth() {
    for class in ["FlameBullet", "FlameShotgunProjectile"] {
        for (block, burns) in [(CRATE, true), (EARTH, false)] {
            let (mut app, place) = beside(block, 12.0);
            let health = *hp(&mut app, (20, 5));
            let mut shot = shot_of(class, 0.0, 0.0);
            (shot.vel.x, shot.life, shot.def.damage) = (-300.0, 0.3, 1);
            put(&mut app, shot, place);
            run_for(&mut app, 0.3, idle());
            let lost = health - *hp(&mut app, (20, 5));
            assert_eq!(lost, i32::from(!burns), "{class} {block}");
            assert_eq!(is_alight(&mut app), burns, "{class} {block}");
        }
    }
}
