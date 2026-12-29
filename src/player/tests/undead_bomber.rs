//! The undead bombers of Hell (`MookSuicideUndead`, `UndeadSuicideAI`).

use super::hanging::{furnish, hall};
use super::*;
use crate::doodads::{
    DoodadSprites, Mook, MookCorpse, MookExtra, MookKind, ThrownMook, spawn_mook_with_vel,
    update_mook_corpses, update_mooks, update_thrown_mooks,
};
use crate::level::Doodad;
use crate::player::bros::spawn_strike;
use crate::undead_bomber::{burn_fuses, spark_fuses};
use crate::vfx::VfxEvent;

const HELL: u8 = 4;
const FLOOR: f32 = 8.0;

pub(super) fn crypt() -> App {
    let mut app = hall(0, None);
    app.add_systems(
        Update,
        (spark_fuses, update_thrown_mooks)
            .chain()
            .after(update_mooks)
            .before(update_mook_corpses),
    );
    app.add_systems(Update, burn_fuses.after(update_mook_corpses));
    app
}

fn bomber(app: &mut App, x: f32, vel: Vec2) -> Entity {
    let sprites = DoodadSprites::default();
    let kind = MookKind::UndeadBomber;
    let feet = Vec2::new(x, FLOOR);
    let world = app.world_mut();
    let commands = &mut world.commands();
    let mook = spawn_mook_with_vel(commands, &sprites, feet, vel, kind, false, false);
    world.flush();
    mook
}

/// A bomber who runs at the hero.
fn alerted_bomber(app: &mut App, x: f32) -> Entity {
    let mook = bomber(app, x, Vec2::ZERO);
    rouse(app, mook);
    let mut ex = app.world_mut().get_mut::<MookExtra>(mook).unwrap();
    ex.mind.light_fuse();
    mook
}

/// A bomber who does nothing.
fn idle_bomber(app: &mut App, x: f32) -> Entity {
    let mook = bomber(app, x, Vec2::ZERO);
    app.world_mut().get_mut::<Mook>(mook).unwrap().stun = 60.0;
    mook
}

fn blow(app: &mut App, damage: i32) {
    let (at, half) = (Vec2::new(160.0, 16.0), Vec2::new(160.0, 16.0));
    let commands = &mut app.world_mut().commands();
    spawn_strike(commands, "", at, half, damage, 9, Vec2::ZERO);
}

/// The place of the first blast and the seconds up to it.
fn first_blast(app: &mut App, seconds: f32) -> Option<(f32, Vec2)> {
    let mut cursor = app
        .world()
        .resource::<Messages<EnemyExplosion>>()
        .get_cursor_current();
    for frame in 1..=(seconds * 60.0) as u32 {
        step_app(app, PlayerInput::default());
        let blasts = app.world().resource::<Messages<EnemyExplosion>>();
        if let Some(blast) = cursor.read(blasts).next() {
            assert_eq!(blast.radius, 40.0);
            return Some((frame as f32 / 60.0, blast.pos));
        }
    }
    None
}

fn state(app: &App, mook: Entity) -> (f32, (usize, usize), bool) {
    let world = app.world();
    let corner = world.get::<Sprite>(mook).unwrap().rect.unwrap().min / BODY_SIZE;
    (
        world.get::<Transform>(mook).unwrap().translation.x,
        (corner.x as usize, corner.y as usize),
        world.get::<ThrownMook>(mook).is_some(),
    )
}

pub(super) fn hero_x(app: &mut App) -> f32 {
    player_state(app).0.x
}

#[test]
fn hell_places_bombers() {
    let mut app = crypt();
    let doodad = Doodad {
        x: 12,
        y: 1,
        dtype: 74,
        variation: 5,
    };
    furnish(&mut app, HELL, doodad);
    let world = app.world_mut();
    let mut mooks = world.query::<(&MookExtra, &Transform)>();
    let (ex, tf) = mooks.single(world).unwrap();
    assert_eq!((ex.kind, ex.hp), (MookKind::UndeadBomber, 3));
    assert_eq!(tf.translation.truncate(), Vec2::new(192.0, 8.0 + 15.0));
}

/// `UndeadSuicideAI.GetInput`: the hero within 54 px makes him leap, and
/// `MookSuicideUndead.Land` ends the leap with a blast.
#[test]
fn a_bomber_runs_up_leaps_and_explodes_where_he_lands() {
    let mut app = crypt();
    let hero = hero_x(&mut app);
    let mook = alerted_bomber(&mut app, hero + 170.0);
    let mut cells = vec![];
    let mut leap = None;
    for _ in 0..180 {
        let (x, cell, flies) = state(&app, mook);
        if flies {
            leap = Some(x);
            break;
        }
        cells.push(cell);
        step_app(&mut app, PlayerInput::default());
    }
    let gap = leap.unwrap() - hero;
    assert!((50.0..=54.0).contains(&gap), "{gap}");
    let mut run: Vec<_> = cells[20..].to_vec();
    run.sort();
    run.dedup();
    assert_eq!(run, [(21, 0), (22, 0), (23, 0), (24, 0)]);

    step_app(&mut app, PlayerInput::default());
    let (_, (col, row), _) = state(&app, mook);
    assert!((21..31).contains(&col) && row == 1, "{col} {row}");
    let (time, at) = first_blast(&mut app, 1.0).unwrap();
    // 180 px/s up and 168 px/s ahead.
    assert!((0.25..0.4).contains(&time), "{time}");
    assert!((at.x - hero).abs() < 12.0, "{at} {hero}");
}

/// `MookSuicide.Update` with `hasCharged`: a spark in every 0.0455 s.
#[test]
fn sparks_fly_off_a_fuse_that_burns() {
    for (kind, is_lit) in [
        (MookKind::UndeadBomber, true),
        (MookKind::Suicide, true),
        (MookKind::Suicide, false),
        (MookKind::Regular, true),
    ] {
        let mut app = crypt();
        let x = hero_x(&mut app) + 150.0;
        let mook = idle_bomber(&mut app, x);
        let world = app.world_mut();
        world.get_mut::<Mook>(mook).unwrap().facing = -1.0;
        let mut ex = world.get_mut::<MookExtra>(mook).unwrap();
        ex.kind = kind;
        if is_lit {
            ex.mind.light_fuse();
        }
        app.world_mut().resource_mut::<Messages<VfxEvent>>().clear();
        let mut sparks = vec![];
        for _ in 0..60 {
            step_app(&mut app, PlayerInput::default());
            let events = app.world().resource::<Messages<VfxEvent>>();
            let new = events.iter_current_update_messages();
            sparks.extend(new.filter_map(|event| match event {
                VfxEvent::BarrelSparks { pos } => Some(*pos),
                _ => None,
            }));
        }
        let count = if is_lit && kind.is_bomber() { 22 } else { 0 };
        assert!(
            sparks.len().abs_diff(count) <= 1,
            "{kind:?}: {}",
            sparks.len()
        );
        let at = Vec2::new(x - 4.0, FLOOR + 10.0);
        assert!(sparks.iter().all(|spark| *spark == at), "{sparks:?} {at}");
    }
}

/// `RunWarning` of `MookSuicide.RunBurning`: only a burning one flashes before the end.
#[test]
fn a_burning_bomber_flashes_before_he_explodes() {
    let mut app = crypt();
    let x = hero_x(&mut app) + 200.0;
    let mook = bomber(&mut app, x, Vec2::ZERO);
    app.world_mut().get_mut::<MookExtra>(mook).unwrap().burning = 1.0;
    let mut flashes = vec![];
    for frame in 0..60 {
        step_app(&mut app, PlayerInput::default());
        let Some(sprite) = app.world().get::<Sprite>(mook) else {
            break;
        };
        if sprite.color != Color::WHITE {
            flashes.push(frame);
        }
    }
    // `burnTime` of 0.35 s goes twice as fast.
    assert_eq!(flashes, [19, 20, 21, 25, 26, 27, 28]);
}

/// `suicideTimer`: 8 s, 3.5 times faster at a wall.
#[test]
fn a_bomber_held_up_by_a_wall_explodes_early() {
    let mut app = crypt();
    let hero = hero_x(&mut app);
    alerted_bomber(&mut app, hero + 170.0);
    run_for(&mut app, 0.1, PlayerInput::default());
    let col = ((hero + 100.0) / TILE).round() as usize;
    let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
    for row in &mut grid.cells[1..5] {
        row[col] = 1;
    }
    let (time, _) = first_blast(&mut app, 4.0).unwrap();
    assert!((2.2..3.2).contains(&time), "{time}");
}

/// `UndeadSuicideAI.DoAlertedThink`: he leaps before a gap in the floor.
#[test]
fn a_bomber_leaps_over_a_gap() {
    let mut app = crypt();
    let hero = hero_x(&mut app);
    let gap = ((hero + 100.0) / TILE).round() as usize;
    app.world_mut().resource_mut::<TerrainGrid>().cells[0][gap] = 0;
    let mook = alerted_bomber(&mut app, hero + 170.0);
    let mut leaps = (0..120).filter_map(|_| {
        step_app(&mut app, PlayerInput::default());
        let (x, _, flies) = state(&app, mook);
        flies.then_some(x)
    });
    let x = leaps.next().unwrap();
    let next = (gap + 1) as f32 * TILE;
    assert!((x - next).abs() < 5.0, "{x} {next}");
}

/// `deathCounter`: 0.7 s.
#[test]
fn the_body_of_a_bomber_explodes_a_little_later() {
    let mut app = crypt();
    let x = hero_x(&mut app) + 150.0;
    idle_bomber(&mut app, x);
    blow(&mut app, 3);
    step_app(&mut app, PlayerInput::default());
    let world = app.world_mut();
    let mut bodies = world.query::<&MookCorpse>();
    assert_eq!(bodies.single(world).unwrap().kind, MookKind::UndeadBomber);
    let (time, _) = first_blast(&mut app, 2.0).unwrap();
    assert!((0.6..0.8).contains(&time), "{time}");
    let world = app.world_mut();
    assert!(world.query::<&MookCorpse>().single(world).is_err());
}

/// `RunWarning`: `!decapitated`.
#[test]
fn a_headless_body_does_not_flash() {
    for headless in [false, true] {
        let mut app = crypt();
        let x = hero_x(&mut app) + 150.0;
        let bomber = idle_bomber(&mut app, x);
        let mut extra = app.world_mut().get_mut::<MookExtra>(bomber).unwrap();
        extra.headless = headless.then_some(9.0);
        blow(&mut app, 3);
        step_app(&mut app, PlayerInput::default());
        let mut flashes = false;
        for _ in 0..40 {
            let world = app.world_mut();
            let mut bodies = world.query::<(&MookCorpse, &Sprite)>();
            let (body, sprite) = bodies.single(world).unwrap();
            assert_eq!(body.headless, headless);
            flashes |= sprite.color != Color::WHITE;
            step_app(&mut app, PlayerInput::default());
        }
        assert_eq!(flashes, !headless);
    }
}

/// `MookSuicideUndead.Gib` and `MookSuicide.Gib`.
#[test]
fn a_bomber_hit_hard_explodes_at_once() {
    for (kind, units) in [
        (
            MookKind::UndeadBomber,
            UnitBlast::new(40.0, 40.0, 440.0, 165.0),
        ),
        (MookKind::Suicide, BOMBER_BLAST),
    ] {
        explodes_at_once(kind, units);
    }
}

fn explodes_at_once(kind: MookKind, units: UnitBlast) {
    let mut app = crypt();
    let x = hero_x(&mut app) + 150.0;
    let bomber = idle_bomber(&mut app, x);
    app.world_mut().get_mut::<MookExtra>(bomber).unwrap().kind = kind;
    blow(&mut app, 14);
    let blast = (0..3).find_map(|_| {
        step_app(&mut app, PlayerInput::default());
        let blasts = app.world().resource::<Messages<Explosion>>();
        blasts.iter_current_update_messages().next().copied()
    });
    assert_eq!(blast.unwrap().units, units);
    // `playerNum` of 10: he does not hurt the hero.
    let kills = app.world().resource::<Messages<EnemyExplosion>>();
    assert_eq!(kills.len(), 0);
    if kind == MookKind::Suicide {
        return;
    }
    // `CreateSlimeExplosion` of red blood.
    let mut events = app.world_mut().resource_mut::<Messages<VfxEvent>>();
    let is_flood = |event: &VfxEvent| matches!(event, VfxEvent::BloodBlast { .. });
    assert_eq!(events.drain().filter(is_flood).count(), 1);
}

/// `MookSuicideUndead.StopBurning`.
#[test]
fn a_burning_bomber_explodes_in_the_end() {
    let mut app = crypt();
    let x = hero_x(&mut app) + 200.0;
    let mook = bomber(&mut app, x, Vec2::ZERO);
    app.world_mut().get_mut::<MookExtra>(mook).unwrap().burning = 1.0;
    let (time, _) = first_blast(&mut app, 2.0).unwrap();
    assert!((0.45..0.55).contains(&time), "{time}");
}

/// `Mook.Land` with `isBouncy`, `FallOnFace`, and `RunFallen`.
#[test]
fn a_tumbling_bomber_falls_on_his_face_and_explodes() {
    let mut app = crypt();
    let x = hero_x(&mut app) + 60.0;
    let mook = bomber(&mut app, x, Vec2::new(100.0, 250.0));
    let world = app.world_mut();
    world.entity_mut(mook).insert(ThrownMook::rolling());
    let mut lies = 0;
    let mut heights = vec![];
    let blast = loop {
        if let Some(blast) = first_blast(&mut app, 1.0 / 60.0) {
            break blast;
        }
        let (_, cell, _) = state(&app, mook);
        let y = app.world().get::<Transform>(mook).unwrap().translation.y;
        heights.push(y - 15.0 - FLOOR);
        if cell.1 == 3 {
            lies += 1;
            assert!((18..32).contains(&cell.0), "{cell:?}");
        }
    };
    // 250 px/s down turn into 125 px/s up.
    let mut hops = heights.split(|&y| y <= 0.0).filter(|hop| !hop.is_empty());
    let bounce = hops.nth(1).unwrap().iter().copied().fold(0.0, f32::max);
    assert!((5.0..9.0).contains(&bounce), "{bounce}");
    assert!((100..=108).contains(&lies), "{lies} frames");
    assert!(blast.1.x > x + 40.0);
}
