//! The lost soul of Hell (`HellLostSoul`, `LostSoulAI`).

use super::blast_throws::last_units;
use super::hanging::{furnish, hall};
use super::*;
use crate::doodads::{
    DoodadSprites, Mook, MookCorpse, MookExtra, MookKind, ThrownMook, apply_explosions,
    spawn_mook_corpse, spawn_mook_with_vel, update_enemy_bullets, update_mook_corpses,
    update_mooks, update_thrown_mooks,
};
use crate::level::Doodad;
use crate::lost_soul::{LostSoul, burst_souls, fly_souls};
use crate::player::bros::return_zone::ReturnZone;
use crate::player::bros::spawn_strike;

const HELL: u8 = 4;
const FLOOR: f32 = 8.0;

fn abyss() -> App {
    let mut app = hall(0, Some(8));
    app.add_systems(
        Update,
        (fly_souls, update_thrown_mooks)
            .chain()
            .after(update_mooks)
            .before(update_mook_corpses),
    );
    app.add_systems(
        Update,
        (burst_souls, apply_explosions, update_enemy_bullets)
            .chain()
            .after(update_mook_corpses),
    );
    app
}

/// An enemy `way` px from the feet of the hero, who looks at him.
fn enemy(app: &mut App, kind: MookKind, way: Vec2) -> Entity {
    let sprites = DoodadSprites::default();
    let feet = Vec2::new(player_state(app).0.x, FLOOR) + way;
    let world = app.world_mut();
    let commands = &mut world.commands();
    let mook = spawn_mook_with_vel(commands, &sprites, feet, Vec2::ZERO, kind, false, false);
    world.flush();
    world.get_mut::<Mook>(mook).unwrap().facing = -way.x.signum();
    mook
}

fn soul(app: &mut App, x: f32, y: f32) -> Entity {
    enemy(app, MookKind::LostSoul, Vec2::new(x, y))
}

fn is_there(app: &App, entity: Entity) -> bool {
    app.world().get_entity(entity).is_ok()
}

fn feet(app: &App, soul: Entity) -> Vec2 {
    let tf = app.world().get::<Transform>(soul).unwrap();
    tf.translation.truncate() - Vec2::new(0.0, 8.0)
}

fn vel(app: &App, soul: Entity) -> Vec2 {
    app.world().get::<Mook>(soul).unwrap().vel
}

fn is_dead(app: &mut App) -> bool {
    let world = app.world_mut();
    world.query::<&PlayerLife>().single(world).unwrap().dead
}

fn strike(app: &mut App, damage: i32) {
    let (at, half) = (Vec2::new(160.0, 72.0), Vec2::new(160.0, 72.0));
    let commands = &mut app.world_mut().commands();
    spawn_strike(commands, "", at, half, damage, 9, Vec2::ZERO);
}

fn dead_soul(app: &mut App, x: f32, hp: i32) -> Entity {
    let sprites = DoodadSprites::default();
    let at = Vec2::new(player_state(app).0.x + x, FLOOR + 9.0);
    let world = app.world_mut();
    let commands = &mut world.commands();
    let (sprites, kind) = (Some(&sprites), MookKind::LostSoul);
    let body = spawn_mook_corpse(commands, sprites, at, Vec2::ZERO, 1.0, kind, Some(hp));
    world.flush();
    body.unwrap()
}

/// Seconds up to the first blast, and its middle.
fn blast(app: &mut App, seconds: f32) -> Option<(f32, Vec2)> {
    let blasts = app.world().resource::<Messages<Explosion>>();
    let mut cursor = blasts.get_cursor_current();
    (1..=(seconds * 60.0) as u32).find_map(|frame| {
        step_app(app, PlayerInput::default());
        let blasts = app.world().resource::<Messages<Explosion>>();
        let blast = cursor.read(blasts).next().copied();
        blast.map(|blast| (frame as f32 / 60.0, blast.pos))
    })
}

fn build_wall(app: &mut App, col: usize) {
    for row in &mut app.world_mut().resource_mut::<TerrainGrid>().cells {
        row[col] = 13;
    }
}

#[test]
fn hell_places_lost_souls() {
    for variation in [8, 9] {
        let mut app = abyss();
        let doodad = Doodad {
            x: 12,
            y: 6,
            dtype: 74,
            variation,
        };
        furnish(&mut app, HELL, doodad);
        let world = app.world_mut();
        let mut mooks = world.query::<(&MookExtra, &Transform, Has<LostSoul>)>();
        let (ex, tf, has_state) = mooks.single(world).unwrap();
        assert_eq!((ex.kind, ex.hp), (MookKind::LostSoul, 3));
        assert_eq!(tf.translation.truncate(), Vec2::new(192.0, 96.0 + 8.0));
        assert!(has_state);
    }
}

/// `LostSoulAI.DoSuspiciousThink`: he looks around, and now and then flies to
/// a cell beside him with 15 px/s.
#[test]
fn a_soul_drifts_about_while_it_sees_nobody() {
    let mut app = abyss();
    build_wall(&mut app, 8);
    let soul = soul(&mut app, 200.0, 80.0);
    let start = feet(&app, soul);
    let mut columns = vec![];
    for _ in 0..900 {
        step_app(&mut app, PlayerInput::default());
        let (at, vel) = (feet(&app, soul), vel(&app, soul));
        assert!(vel.x.abs() <= 15.01 && vel.y.abs() <= 60.01, "{vel}");
        assert!(at.y > start.y - 24.0, "{at}");
        columns.push(crate::hanging::cell_of(at.x));
    }
    columns.dedup();
    assert!(columns.len() > 1, "{columns:?}");
    let ex = app.world().get::<MookExtra>(soul).unwrap();
    assert_eq!(ex.hp, 3);
}

/// `LostSoulAI.PrepareToDive`: 1 s, and `diveDelayDuration` of 0.15 s; then he
/// flies at the hero, faster and faster.
#[test]
fn a_soul_dives_at_the_hero_it_sees() {
    let mut app = abyss();
    let soul = soul(&mut app, 200.0, 70.0);
    let start = feet(&app, soul);
    run_for(&mut app, 1.1, PlayerInput::default());
    assert!(feet(&app, soul).distance(start) < 30.0);
    assert!(vel(&app, soul).length() < 25.0);
    let (mut speeds, mut last) = (vec![], start);
    while is_there(&app, soul) {
        speeds.push(vel(&app, soul).length());
        last = feet(&app, soul);
        step_app(&mut app, PlayerInput::default());
        assert!(speeds.len() < 360, "no blast");
    }
    let fast: Vec<f32> = speeds.into_iter().filter(|&s| s > 50.0).collect();
    assert!((56.0..58.0).contains(&fast[0]), "{}", fast[0]);
    assert!(fast.last().unwrap() > &100.0);
    let hero = player_state(&mut app).0;
    assert!(last.distance(hero) < 30.0, "{last}");
}

/// `HellLostSoul.RunDiving`: it hangs in the zone of Mr. Anderbro, flies back,
/// and falls after 0.4 to 0.8 s.
#[test]
fn a_diving_soul_is_turned_back_by_the_zone() {
    let mut app = abyss();
    let soul = soul(&mut app, 200.0, 70.0);
    let hero = player_state(&mut app).0;
    let mut zone = ReturnZone::new(PlayerSlot::P1, hero, 1.0);
    zone.life = 60.0;
    let set_zones = |app: &mut App, zones: Vec<ReturnZone>| {
        let mut buffs = app.world_mut().resource_mut::<ActiveSpecialBuffs>();
        buffs.return_zones = zones;
    };
    set_zones(&mut app, vec![zone]);
    let mut slow = 0;
    for _ in 0..360 {
        step_app(&mut app, PlayerInput::default());
        let is_near = feet(&app, soul).distance(hero) < 50.0;
        slow += u32::from(is_near && vel(&app, soul).length() < 1.0);
    }
    assert!(slow > 60, "it hangs: {slow}");
    // It does not strike him on the way back.
    let mut tf = app.world_mut().get_mut::<Transform>(soul).unwrap();
    tf.translation.x = hero.x;
    tf.translation.y = hero.y + 14.0;
    run_for(&mut app, 0.1, PlayerInput::default());
    assert!(is_there(&app, soul) && !is_dead(&mut app));

    let start = feet(&app, soul);
    set_zones(&mut app, vec![]);
    run_for(&mut app, 0.35, PlayerInput::default());
    let way = vel(&app, soul);
    assert!(way.x > 100.0 && way.y > 0.0, "{way}");
    assert!(feet(&app, soul).x > start.x + 30.0);
    let blind = |app: &App| {
        let body = app.world().get::<MookExtra>(soul);
        body.is_some_and(|ex| ex.blind == 9.0)
    };
    let is_blinded = (0..60).any(|_| {
        step_app(&mut app, PlayerInput::default());
        blind(&app)
    });
    assert!(is_blinded);
    let (_, at) = blast(&mut app, 3.0).unwrap();
    assert!(at.x > start.x + 100.0 && at.y == FLOOR, "{at}");
    assert!(!is_dead(&mut app));
}

/// `HeroController.CanSeePlayer` with a direction, and `FullyAlert`.
#[test]
fn a_soul_sees_only_what_is_before_and_below_it() {
    let sees = |x: f32, y: f32, facing: f32| {
        let mut app = abyss();
        let soul = soul(&mut app, x, y);
        app.world_mut().get_mut::<Mook>(soul).unwrap().facing = facing;
        run_for(&mut app, 1.0, PlayerInput::default());
        app.world().get::<LostSoul>(soul).unwrap().is_alerted()
    };
    assert!(sees(150.0, 60.0, -1.0));
    assert!(!sees(150.0, 60.0, 1.0));
    assert!(!sees(150.0, 116.0, -1.0));
}

/// `AlienMosquito.Damage` and `BackSomersault`; it lies no longer than 0.4 s.
#[test]
fn a_hit_soul_falls_and_goes_off_on_the_ground() {
    let mut app = abyss();
    let soul = soul(&mut app, 150.0, 60.0);
    run_for(&mut app, 1.3, PlayerInput::default());
    strike(&mut app, 1);
    run_for(&mut app, 0.05, PlayerInput::default());
    assert!(app.world().get::<ThrownMook>(soul).is_some());
    let (time, at) = blast(&mut app, 2.0).unwrap();
    assert!(time > 0.2, "{time}");
    assert!(at.y < 32.0, "{at}");
    assert!(!is_there(&app, soul));
}

/// `HellLostSoul.Update`: 0.4 s on the ground in all.
#[test]
fn a_stunned_soul_goes_off_on_the_ground() {
    let mut app = abyss();
    let soul = soul(&mut app, 150.0, 20.0);
    app.world_mut().get_mut::<Mook>(soul).unwrap().stun = 9.0;
    let (time, at) = blast(&mut app, 2.0).unwrap();
    assert!((0.5..0.8).contains(&time), "{time}");
    assert_eq!(at.y, FLOOR);
    let units = UnitBlast::new(55.2, 36.0, 500.0, 300.0).raised(3.0);
    assert_eq!(last_units(&app), units);
}

/// `Map.ExplodeUnits`: 36 px for the enemies, and 16.8 px for the hero.
#[test]
fn the_blast_of_a_soul_reaches_enemies_farther_than_the_hero() {
    for (x, kills_hero) in [(12.0, true), (24.0, false)] {
        let mut app = abyss();
        let near = enemy(&mut app, MookKind::Regular, Vec2::new(x + 32.0, 0.0));
        let far = enemy(&mut app, MookKind::Regular, Vec2::new(x + 60.0, 0.0));
        for mook in [near, far] {
            app.world_mut().get_mut::<Mook>(mook).unwrap().stun = 9.0;
        }
        dead_soul(&mut app, x, -1);
        let (time, _) = blast(&mut app, 1.0).unwrap();
        assert!((0.4..0.5).contains(&time), "{time}");
        run_for(&mut app, 0.1, PlayerInput::default());
        assert!(!is_there(&app, near));
        assert!(is_there(&app, far));
        assert_eq!(is_dead(&mut app), kills_hero, "{x}");
    }
}

/// `AlienMosquito.Gib`: a soul that is torn apart goes off at once and does no
/// harm to the hero.
#[test]
fn a_torn_soul_spares_the_hero() {
    let mut app = abyss();
    dead_soul(&mut app, 8.0, -11);
    let mook = enemy(&mut app, MookKind::Regular, Vec2::new(40.0, 0.0));
    let (time, _) = blast(&mut app, 1.0).unwrap();
    assert!(time < 0.05, "{time}");
    run_for(&mut app, 0.1, PlayerInput::default());
    assert!(!is_there(&app, mook));
    assert!(!is_dead(&mut app));
    let world = app.world_mut();
    let mut bodies = world.query::<&MookCorpse>();
    let bodies = bodies.iter(world);
    assert_eq!(bodies.filter(|b| b.kind == MookKind::LostSoul).count(), 0);
}

/// `LostSoulAI.takeOffDelay`: the souls of the catcher rise from the ground.
#[test]
fn an_alerted_soul_takes_off_and_dives() {
    let mut app = abyss();
    let sprites = DoodadSprites::default();
    let at = Vec2::new(player_state(&mut app).0.x + 200.0, FLOOR);
    let (kind, up) = (MookKind::LostSoul, Vec2::new(0.0, 300.0));
    let world = app.world_mut();
    let commands = &mut world.commands();
    let soul = spawn_mook_with_vel(commands, &sprites, at, up, kind, false, true);
    commands.entity(soul).insert(ThrownMook::knocked());
    world.flush();
    let mut landed = None;
    let (mut top, mut last) = (0.0_f32, at);
    for frame in 0..600 {
        step_app(&mut app, PlayerInput::default());
        if !is_there(&app, soul) {
            break;
        }
        if app.world().get::<ThrownMook>(soul).is_none() {
            landed.get_or_insert(frame);
            last = feet(&app, soul);
            top = top.max(last.y);
        }
    }
    assert!(landed.is_some());
    assert!(!is_there(&app, soul));
    assert!(top > FLOOR + 10.0, "{top}");
    assert!(last.x < at.x - 40.0, "{last}");
}
