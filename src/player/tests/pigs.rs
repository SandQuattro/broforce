//! The pigs of "Mega Satan" (`Animal`, `AnimalAI`).

use super::barrels::wait_until;
use super::beefy_satan::place_hero;
use super::climbers::{alien, at, cave, feet, idle, mook};
use super::hanging::{furnish_all, hall};
use super::*;
use crate::alarms::Alert;
use crate::doodads::{
    DoodadSprites, EnemyBullet, Mook, MookCorpse, MookExtra, MookKind, ThrownMook,
    spawn_mook_corpse, update_mook_corpses, update_mooks,
};
use crate::hanging::cell_of;
use crate::level::{Doodad, load_mission_level};
use crate::pigs::{fall_on_others, lay_backs, scare_pigs};
use crate::player::bros::macbrover::TurkeyLure;
use crate::player::bros::spawn_strike;
use crate::vehicles::ride_roofs;

const PIG: MookKind = MookKind::Pig;
const FRAME: f32 = 1.0 / 60.0;
/// Makes a noise at a place.
type Maker = fn(&mut App, Vec2);

/// The hero in the middle of the column 3, and a pig in every one of `places`.
fn pen(rows: &[&str], places: &[(i32, i32)]) -> App {
    let mut app = cave(rows, at(3, 1));
    let pig = |&(x, y): &(i32, i32)| Doodad {
        x,
        y,
        dtype: 8,
        variation: 0,
    };
    furnish_all(&mut app, 4, places.iter().map(pig).collect());
    let systems = (scare_pigs, fall_on_others, lay_backs, ride_roofs).chain();
    let systems = systems.after(update_mooks).before(update_mook_corpses);
    app.add_systems(Update, systems);
    app
}

/// A hall of `height` cells above its floor.
fn meadow(height: usize, places: &[(i32, i32)]) -> App {
    let (rock, air) = ("#".repeat(40), format!("#{}#", ".".repeat(38)));
    let mut rows = vec![rock.as_str()];
    rows.extend(vec![air.as_str(); height]);
    rows.push(&rock);
    pen(&rows, places)
}

/// From the left to the right.
fn pigs(app: &mut App) -> Vec<Entity> {
    let world = app.world_mut();
    let mut mooks = world.query::<(Entity, &MookExtra, &Transform)>();
    let mut pigs: Vec<_> = mooks
        .iter(world)
        .filter(|(_, ex, _)| ex.kind == PIG)
        .map(|(pig, _, tf)| (tf.translation.x, pig))
        .collect();
    pigs.sort_by(|a, b| a.0.total_cmp(&b.0));
    pigs.into_iter().map(|(_, pig)| pig).collect()
}

fn cell(app: &App, body: Entity) -> (usize, usize) {
    let rect = app.world().get::<Sprite>(body).unwrap().rect.unwrap();
    assert_eq!(rect.size(), Vec2::splat(32.0));
    let corner = rect.min / 32.0;
    (corner.x as usize, corner.y as usize)
}

fn stands(cell: (usize, usize)) -> bool {
    (25..31).contains(&cell.0) && cell.1 == 0
}

fn runs(cell: (usize, usize)) -> bool {
    cell.0 < 8 && cell.1 == 1
}

fn is_scared(app: &App, pig: Entity) -> bool {
    app.world().get::<MookExtra>(pig).unwrap().panic > 0.0
}

fn health(app: &App, mook: Entity) -> i32 {
    app.world().get::<MookExtra>(mook).unwrap().hp
}

/// How often `sfx` has sounded in `seconds`.
fn listen(app: &mut App, sfx: Sfx, seconds: f32) -> usize {
    let mut sounds = 0;
    for _ in 0..(seconds / FRAME).round() as usize {
        step_app(app, idle());
        let new = app.world().resource::<Messages<Sfx>>();
        let new = new.iter_current_update_messages();
        sounds += new.filter(|&&sound| sound == sfx).count();
    }
    sounds
}

fn blast(app: &mut App, pos: Vec2) {
    let blast = Explosion {
        pos,
        radius: 1.0,
        damage: 0,
    };
    app.world_mut().write_message(blast);
}

/// An enemy who stands still with `hp` points of health.
fn prey(app: &mut App, feet: Vec2, hp: i32) -> Entity {
    let prey = spawn_mook(app, feet, hp);
    app.world_mut().get_mut::<Mook>(prey).unwrap().stun = 60.0;
    prey
}

/// A pig that falls from a height and faces right.
fn drop_pig(app: &mut App, feet: Vec2) -> Entity {
    let pig = alien(app, PIG, feet, false);
    let mut mook = app.world_mut().get_mut::<Mook>(pig).unwrap();
    (mook.grounded, mook.facing) = (false, 1.0);
    pig
}

#[test]
fn two_pigs_of_mega_satan_stand_on_their_ground() {
    let mut level = load_mission_level(&local_assets_dir(), 23);
    let mut app = hall(0, None);
    app.insert_resource(TerrainGrid::from_level(&level));
    level.doodads.retain(|doodad| doodad.dtype == 8);
    furnish_all(&mut app, 4, level.doodads);
    run_for(&mut app, 0.3, idle());
    let pigs = pigs(&mut app);
    let places: Vec<_> = pigs.iter().map(|&pig| feet(&app, pig)).collect();
    assert_eq!(places, [at(118, 35), at(123, 31)]);
    for pig in pigs {
        assert_eq!((mook(&app, pig).facing, health(&app, pig)), (1.0, 3));
        assert!(stands(cell(&app, pig)), "{:?}", cell(&app, pig));
    }
}

/// `AnimalAI.DoIdleThink` and `patrolBlocksRadius`; `Attract`, `HearSound`, and
/// `FullyAlert` do nothing.
#[test]
fn a_calm_pig_strolls_about_its_place_and_minds_nobody() {
    let mut app = meadow(3, &[(20, 1)]);
    let pig = pigs(&mut app)[0];
    place_hero(&mut app, at(17, 1));
    let turkey = TurkeyLure {
        stuck_left: false,
        stuck_right: false,
        stuck_up: false,
        height_off_ground: 0.0,
        anim_time: 0.0,
    };
    let bait = at(27, 1).extend(0.0);
    app.world_mut()
        .spawn((turkey, Transform::from_translation(bait)));
    let alert = Alert {
        at: at(17, 1),
        reach: Vec2::splat(500.0),
        hero: Some(at(17, 1)),
    };
    app.world_mut().write_message(alert);
    run_for(&mut app, 0.1, idle());
    assert_eq!(mook(&app, pig).facing, 1.0);

    let (mut columns, mut rests) = ([0; 40], 0);
    for _ in 0..3600 {
        let before = feet(&app, pig).x;
        step_app(&mut app, idle());
        let (now, look) = (feet(&app, pig).x, cell(&app, pig));
        columns[(now / TILE).round() as usize] += 1;
        if now == before {
            rests += 1;
        }
        assert!((now - before).abs() <= 70.0 * FRAME + 0.01);
        assert!(stands(look) || runs(look), "{look:?}");
        assert!(now != before || !runs(look) || rests > 0, "{look:?}");
    }
    let seen: Vec<_> = (0..40).filter(|&col| columns[col] > 0).collect();
    assert_eq!(seen, [18, 19, 20, 21, 22]);
    assert!((2000..3300).contains(&rests), "{rests}");
    assert!(!is_scared(&app, pig));
}

/// `Map.DisturbWildLife`: `hearingRangeX` 50 and `hearingRangeY` 200 beyond the reach
/// of the noise.
#[test]
fn a_pig_hears_the_blasts_and_the_shots_of_the_heroes() {
    let by_blast = |app: &mut App, at: Vec2| blast(app, at);
    let by_shot = |app: &mut App, at: Vec2| {
        let world = app.world_mut();
        let (half, force) = (Vec2::ONE, Vec2::ZERO);
        spawn_strike(&mut world.commands(), "", at, half, 0, 1, force);
        world.flush();
    };
    let by_enemy = |app: &mut App, at: Vec2| {
        let vel = Vec2::ZERO;
        let at = Transform::from_translation(at.extend(0.0));
        let shot = (EnemyBullet { vel, life: 1.0 }, Sprite::default(), at);
        app.world_mut().spawn(shot);
    };
    let noises: [(Maker, Vec2, bool); 9] = [
        (by_blast, Vec2::new(-169.0, 0.0), true),
        (by_blast, Vec2::new(-171.0, 0.0), false),
        (by_blast, Vec2::new(169.0, 0.0), true),
        (by_blast, Vec2::new(8.0, 319.0), true),
        (by_blast, Vec2::new(8.0, 321.0), false),
        (by_shot, Vec2::new(-129.0, 0.0), true),
        (by_shot, Vec2::new(-131.0, 0.0), false),
        (by_shot, Vec2::new(129.0, 20.0), true),
        (by_enemy, Vec2::new(-30.0, 30.0), false),
    ];
    for (i, (noise, from, scares)) in noises.into_iter().enumerate() {
        let mut app = meadow(3, &[(20, 1)]);
        let pig = pigs(&mut app)[0];
        let start = feet(&app, pig);
        noise(&mut app, start + from);
        run_for(&mut app, 0.3, idle());
        assert_eq!(is_scared(&app, pig), scares, "{i}");
        let moved = feet(&app, pig).x - start.x;
        let away = if scares { -from.x.signum() } else { 0.0 };
        assert!(moved * away > 10.0 || away == 0.0 && moved == 0.0, "{i}");
    }
}

/// `Animal.Alert` and `AnimalAI.Panic`.
#[test]
fn a_scared_pig_squeals_once_runs_for_a_while_and_comes_back() {
    let mut app = meadow(3, &[(20, 1)]);
    let pig = pigs(&mut app)[0];
    blast(&mut app, at(17, 1));
    assert_eq!(listen(&mut app, Sfx::PigPanic, 0.5), 1);
    assert!(is_scared(&app, pig) && runs(cell(&app, pig)));
    // The next noise keeps it running, but does not turn it.
    blast(&mut app, at(28, 1));
    assert_eq!(listen(&mut app, Sfx::PigPanic, 0.85), 0);
    assert!(is_scared(&app, pig));
    run_for(&mut app, 0.1, idle());
    assert!(!is_scared(&app, pig));
    let ran = feet(&app, pig).x - at(20, 1).x;
    assert!((85.0..=100.0).contains(&ran), "{ran}");
    // It rests, and goes home.
    let wide = 2.0 * TILE + 4.0;
    let is_home = |app: &mut App| (feet(app, pig).x - at(20, 1).x).abs() < wide;
    run_for(&mut app, 1.5, idle());
    wait_until(&mut app, "it comes home", is_home);
    blast(&mut app, at(17, 1));
    assert_eq!(listen(&mut app, Sfx::PigPanic, 0.5), 1);
}

/// `Animal.GetGroundHeightGround`; `mook` of `PolymorphicAI` is null, so that nobody
/// tells it of a wall.
#[test]
fn a_pig_runs_over_the_edge_and_cannot_get_home() {
    let mut app = pen(
        &[
            "####################",
            "#..................#",
            "#..................#",
            "#..................#",
            "########...........#",
            "########...........#",
            "####################",
        ],
        &[(6, 3)],
    );
    let pig = pigs(&mut app)[0];
    assert_eq!(feet(&app, pig), at(6, 3));
    blast(&mut app, at(3, 3));
    let below = |app: &mut App| feet(app, pig).y == at(0, 1).y;
    wait_until(&mut app, "it falls", below);
    run_for(&mut app, 1.0, idle());
    let (mut spells, mut spell) = (vec![], 0);
    for _ in 0..1500 {
        let before = feet(&app, pig).x;
        step_app(&mut app, idle());
        if runs(cell(&app, pig)) && feet(&app, pig).x == before {
            spell += 1;
        } else if spell > 0 {
            spells.push(spell);
            spell = 0;
        }
    }
    let step = 7.5 * TILE + 5.0;
    assert!((feet(&app, pig).x - step).abs() < 0.1);
    spells.retain(|&spell| spell > 5);
    assert!(spells.len() >= 3, "{spells:?}");
    for spell in spells {
        // `timeOnSameSpot`.
        assert!((100..=122).contains(&spell), "{spell}");
    }
}

/// `AnimateRunning`: with dust under its feet.
#[test]
fn a_scared_pig_does_not_turn_at_a_wall() {
    let mut app = meadow(3, &[(36, 1)]);
    let pig = pigs(&mut app)[0];
    blast(&mut app, at(33, 1));
    let mut dust = 0;
    for _ in 0..52 {
        step_app(&mut app, idle());
        let events = app.world().resource::<Messages<VfxEvent>>();
        let new = events.iter_current_update_messages();
        dust += new
            .filter(|event| matches!(event, VfxEvent::Dust { .. }))
            .count();
    }
    assert!(is_scared(&app, pig) && runs(cell(&app, pig)));
    let wall = 38.5 * TILE - 5.0;
    assert!((feet(&app, pig).x - wall).abs() < 0.1);
    assert_eq!(mook(&app, pig).facing, 1.0);
    assert!((4..=8).contains(&dust), "{dust}");
}

#[test]
fn a_pig_jumps_down_on_its_way_home() {
    let mut app = pen(
        &[
            "####################",
            "#..................#",
            "#..................#",
            "#..................#",
            "#...........###....#",
            "####################",
        ],
        &[(6, 1)],
    );
    let pig = pigs(&mut app)[0];
    run_for(&mut app, 0.1, idle());
    let up = at(13, 2) + Vec2::Y * PIG.frame_dims().2;
    let mut tf = app.world_mut().get_mut::<Transform>(pig).unwrap();
    (tf.translation.x, tf.translation.y) = up.into();
    run_for(&mut app, 7.0, idle());
    let now = feet(&app, pig);
    assert!(
        now.y == at(0, 1).y && (4..=8).contains(&cell_of(now.x)),
        "{now}"
    );
}

/// `BroBase.ThrowBackMook` and `Mook.Tumble` are not for an `Animal`.
#[test]
fn a_blast_knocks_a_pig_up_without_a_somersault() {
    assert!(!PIG.can_be_thrown());
    let mut app = meadow(6, &[(20, 1)]);
    let pig = pigs(&mut app)[0];
    let blast = Explosion {
        pos: at(19, 1),
        radius: 14.0,
        damage: 1,
    };
    app.world_mut().write_message(blast);
    let flies = |app: &mut App| feet(app, pig).y > at(0, 1).y + 5.0;
    wait_until(&mut app, "it flies", flies);
    assert!(app.world().get::<ThrownMook>(pig).is_none());
    assert!(stands(cell(&app, pig)));
}

/// `Animal.RunFalling`: `Map.HitLivingUnits` that does not penetrate.
#[test]
fn a_pig_crushes_one_enemy_and_bounces() {
    for is_dead in [false, true] {
        let mut app = meadow(6, &[]);
        let both = [0.0, 3.0].map(|x| prey(&mut app, at(20, 1) + Vec2::X * x, 10));
        let high = at(20, 1) + Vec2::Y * 50.0;
        let pig = if is_dead {
            let world = app.world_mut();
            let sprites = DoodadSprites::default();
            let (pos, vel) = (high + Vec2::Y * 16.0, Vec2::ZERO);
            let commands = &mut world.commands();
            let body = spawn_mook_corpse(commands, Some(&sprites), pos, vel, 1.0, PIG, Some(0));
            world.flush();
            body.unwrap()
        } else {
            drop_pig(&mut app, high)
        };
        let left = |app: &App| both.map(|prey| health(app, prey)).iter().sum::<i32>();
        wait_until(&mut app, "it crushes", |app| left(app) < 20);
        assert_eq!(left(&app), 17);
        let world = app.world();
        let live = world.get::<Mook>(pig).map(|mook| mook.vel.y);
        let vel = live.or(world.get::<MookCorpse>(pig).map(|body| body.vel.y));
        // The gravity of one frame may have slowed it.
        assert!((141.0..=160.0).contains(&vel.unwrap()), "{vel:?}");
        let sounds = world.resource::<Messages<Sfx>>();
        let new = sounds.iter_current_update_messages();
        assert_eq!(new.filter(|&&sound| sound == Sfx::PigSquash).count(), 1);
    }
}

#[test]
fn a_crushed_enemy_dies_and_flies_ahead_of_the_pig() {
    let mut app = meadow(6, &[]);
    prey(&mut app, at(20, 1), 3);
    drop_pig(&mut app, at(20, 1) + Vec2::Y * 50.0);
    let killed = |app: &mut App| barrels::count::<MookCorpse>(app) == 1;
    wait_until(&mut app, "he dies", killed);
    let world = app.world_mut();
    let body = world.query::<&MookCorpse>().single(world).unwrap();
    assert_eq!((body.kind, body.vel.x), (MookKind::Regular, 100.0));
}

/// It hits with the number of an enemy, only in a fast fall, and never itself.
#[test]
fn a_pig_hurts_neither_the_hero_nor_those_beside_it() {
    let mut app = meadow(6, &[(24, 1)]);
    place_hero(&mut app, at(20, 1));
    let beside = prey(&mut app, at(24, 1), 10);
    let falling = drop_pig(&mut app, at(20, 1) + Vec2::Y * 50.0);
    // Falls at less than 50 px/s.
    let low = drop_pig(&mut app, at(24, 1) + Vec2::Y);
    run_for(&mut app, 1.0, idle());
    assert_eq!(health(&app, beside), 10);
    assert_eq!([falling, low].map(|pig| health(&app, pig)), [3, 3]);
    let world = app.world_mut();
    let life = world.query::<&PlayerLife>().single(world).unwrap();
    assert!(!life.dead);
}

/// `Platform` of the prefab.
#[test]
fn the_hero_rides_on_the_back_of_a_pig() {
    let mut app = meadow(6, &[(20, 1)]);
    let pig = pigs(&mut app)[0];
    place_hero(&mut app, at(20, 1) + Vec2::Y * 20.0);
    run_for(&mut app, 0.4, idle());
    let seat = |app: &mut App| {
        let (hero, grounded, _) = player_state(app);
        assert!(grounded, "{hero}");
        hero - feet(app, pig)
    };
    assert_eq!(seat(&mut app), Vec2::new(0.0, 12.0));
    let strolls = |app: &mut App| (feet(app, pig).x - at(20, 1).x).abs() > TILE - 5.0;
    let mut trips = 0;
    while !strolls(&mut app) {
        step_app(&mut app, idle());
        assert!((seat(&mut app) - Vec2::new(0.0, 12.0)).length() < 0.1);
        trips += 1;
        assert!(trips < 3000, "it stays");
    }
    // A dead one carries him too.
    let shot = feet(&app, pig) + Vec2::new(0.0, 6.0);
    let world = app.world_mut();
    let half = Vec2::splat(4.0);
    spawn_strike(&mut world.commands(), "", shot, half, 3, 9, Vec2::ZERO);
    world.flush();
    let killed = |app: &mut App| barrels::count::<MookCorpse>(app) == 1;
    wait_until(&mut app, "it dies", killed);
    run_for(&mut app, 0.5, idle());
    let (hero, grounded, _) = player_state(&mut app);
    assert!(grounded && hero.y == at(0, 1).y + 12.0, "{hero}");
    // He gets down through it.
    run_for(&mut app, 0.4, hold(false, true, false, false));
    assert_eq!(player_state(&mut app).0.y, at(0, 1).y);
}

/// `Animal.AnimateIdle` also in the air and to the music of Mariachi Brommando.
#[test]
fn a_pig_has_no_frames_for_a_jump_or_a_dance() {
    let mut app = meadow(6, &[(20, 1)]);
    let pig = pigs(&mut app)[0];
    app.world_mut().get_mut::<MookExtra>(pig).unwrap().dance = 0.4;
    let mut looks = vec![];
    for _ in 0..20 {
        step_app(&mut app, idle());
        looks.push(cell(&app, pig));
    }
    // A frame each 0.066 s, and each 0.12 s when it is upset.
    let changes =
        |looks: &[(usize, usize)]| looks.windows(2).filter(|two| two[0] != two[1]).count();
    assert!((4..=5).contains(&changes(&looks)), "{looks:?}");
    let falling = drop_pig(&mut app, at(10, 1) + Vec2::Y * 50.0);
    app.world_mut().get_mut::<MookExtra>(falling).unwrap().panic = 1.0;
    let mut upset = vec![];
    for _ in 0..16 {
        step_app(&mut app, idle());
        upset.push(cell(&app, falling));
        assert!(!mook(&app, falling).grounded);
    }
    assert!((1..=2).contains(&changes(&upset)), "{upset:?}");
    looks.extend(upset);
    assert!(looks.iter().all(|&look| stands(look)), "{looks:?}");
}

/// The clips of its `SoundHolder` and the cells of the dead.
#[test]
fn a_dead_pig_lies_as_it_fell() {
    let mut app = meadow(6, &[(20, 1)]);
    let pig = pigs(&mut app)[0];
    app.world_mut().get_mut::<MookExtra>(pig).unwrap().hp = 1;
    let shot = feet(&app, pig) + Vec2::new(0.0, 6.0);
    let world = app.world_mut();
    let half = Vec2::splat(4.0);
    let force = Vec2::new(30.0, 120.0);
    spawn_strike(&mut world.commands(), "", shot, half, 1, 9, force);
    world.flush();
    let screams = |app: &mut App| listen(app, Sfx::PigDeath, FRAME) == 1;
    wait_until(&mut app, "it dies", screams);
    let world = app.world_mut();
    let mut bodies = world.query::<(Entity, &MookCorpse)>();
    let (body, corpse) = bodies.single(world).unwrap();
    assert_eq!(corpse.kind, PIG);
    assert_eq!(cell(&app, body), (4, 0));
    run_for(&mut app, 1.0, idle());
    assert_eq!(cell(&app, body), (5, 0));
}
