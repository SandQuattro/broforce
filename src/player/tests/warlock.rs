//! The warlock of Hell with his portal (`Warlock`, `MookWarlockAI`,
//! `WarlockPortalProjectileGuided`, and `WarlockPortal`).

use super::hanging::{furnish, hall};
use super::*;
use crate::doodads::{
    DoodadSprites, Mook, MookExtra, MookKind, ThrownMook, spawn_mook_with_vel, update_mook_corpses,
    update_mooks, update_thrown_mooks,
};
use crate::level::Doodad;
use crate::player::bros::brade::BradeAfterimage;
use crate::undead_bomber::{burn_fuses, leap_undead_bombers};
use crate::warlock::{Lifted, Portal, Spell, cast_spells, fly_spells, run_portals};

const HELL: u8 = 4;
const FLOOR: f32 = 8.0;

fn crypt() -> App {
    let mut app = hall(0, None);
    app.add_systems(
        Update,
        (
            cast_spells,
            fly_spells,
            run_portals,
            leap_undead_bombers,
            update_thrown_mooks,
        )
            .chain()
            .after(update_mooks)
            .before(update_mook_corpses),
    );
    app.add_systems(Update, burn_fuses.after(update_mook_corpses));
    app
}

fn warlock(app: &mut App, feet: Vec2) -> Entity {
    let (sprites, kind) = (DoodadSprites::default(), MookKind::Warlock);
    let world = app.world_mut();
    let commands = &mut world.commands();
    let mook = spawn_mook_with_vel(commands, &sprites, feet, Vec2::ZERO, kind, false, false);
    world.flush();
    mook
}

fn before_hero(app: &mut App, dx: f32) -> Vec2 {
    Vec2::new(player_state(app).0.x + dx, FLOOR)
}

fn cell(app: &App, entity: Entity) -> (usize, usize) {
    let sprite = app.world().get::<Sprite>(entity).unwrap();
    let corner = sprite.rect.unwrap().min / BODY_SIZE;
    (corner.x as usize, corner.y as usize)
}

fn at(app: &App, entity: Entity) -> Vec2 {
    let tf = app.world().get::<Transform>(entity).unwrap();
    tf.translation.truncate()
}

fn only<C: Component>(app: &mut App) -> Option<Entity> {
    let world = app.world_mut();
    let mut found = world.query_filtered::<Entity, With<C>>();
    let found: Vec<_> = found.iter(world).collect();
    assert!(found.len() < 2, "{} at once", found.len());
    found.first().copied()
}

/// Seconds up to the first `C`.
fn wait_for<C: Component>(app: &mut App, seconds: f32) -> Option<(f32, Entity)> {
    (1..=(seconds * 60.0) as u32).find_map(|frame| {
        step_app(app, PlayerInput::default());
        only::<C>(app).map(|entity| (frame as f32 / 60.0, entity))
    })
}

fn hurt(app: &mut App, mook: Entity) {
    app.world_mut().get_mut::<MookExtra>(mook).unwrap().hp -= 1;
}

#[test]
fn hell_places_warlocks() {
    let mut app = crypt();
    let doodad = Doodad {
        x: 12,
        y: 1,
        dtype: 74,
        variation: 3,
    };
    furnish(&mut app, HELL, doodad);
    let world = app.world_mut();
    let (ex, tf) = world
        .query::<(&MookExtra, &Transform)>()
        .single(world)
        .unwrap();
    assert_eq!((ex.kind, ex.hp), (MookKind::Warlock, 3));
    assert_eq!(tf.translation.truncate(), Vec2::new(192.0, 8.0 + 15.0));
}

/// `MookWarlockAI.LookForEnemy` asks for the distance alone, and
/// `Warlock.AnimateIdle` shows the gesture of 16 frames.
#[test]
fn a_warlock_feels_the_hero_through_walls_and_casts() {
    let mut app = crypt();
    let feet = before_hero(&mut app, 200.0);
    app.world_mut().resource_mut::<TerrainGrid>().cells[1][10] = 13;
    let mook = warlock(&mut app, feet);
    let (time, spell) = wait_for::<Spell>(&mut app, 3.0).unwrap();
    // 0.33 s, and then 13 frames of 0.06 s.
    assert!((1.0..1.25).contains(&time), "{time}");
    assert_eq!(cell(&app, mook), (13, 11));
    assert!(app.world().get::<Mook>(mook).unwrap().facing < 0.0);
    assert!(at(&app, spell).distance(feet + Vec2::new(0.0, 8.0)) < 4.0);
    assert!(app.world().get::<Mook>(mook).unwrap().vel.x.abs() < 0.1);
}

#[test]
fn a_warlock_feels_no_hero_who_is_300_px_away() {
    let mut app = crypt();
    let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
    grid.width = 30;
    for (row, cells) in grid.cells.iter_mut().enumerate() {
        cells.resize(30, if row == 0 { 2 } else { 0 });
    }
    // He walks up to 32 px to each side.
    let feet = before_hero(&mut app, 340.0);
    warlock(&mut app, feet);
    assert!(wait_for::<Spell>(&mut app, 3.0).is_none());
}

/// Runs up to the portal, which opens in the cell above the floor.
fn summon(app: &mut App, dx: f32) -> (Entity, Entity) {
    let feet = before_hero(app, dx);
    let mook = warlock(app, feet);
    let (_, portal) = wait_for::<Portal>(app, 6.0).unwrap();
    (mook, portal)
}

#[test]
fn the_spell_opens_a_portal_that_throws_a_bomber_at_the_hero() {
    let mut app = crypt();
    let (_, portal) = summon(&mut app, 200.0);
    let hero = player_state(&mut app).0;
    let mouth = at(&app, portal);
    assert_eq!(mouth.y, 16.0);
    assert_eq!(mouth.x % 16.0, 0.0);
    assert!((mouth.x - hero.x).abs() < 70.0, "{mouth} {hero}");
    assert!(only::<Spell>(&mut app).is_none());

    let (time, bomber) = wait_for::<Lifted>(&mut app, 1.0).unwrap();
    // Six frames of 0.034 s.
    assert!((0.18..0.24).contains(&time), "{time}");
    let ex = app.world().get::<MookExtra>(bomber).unwrap();
    assert_eq!(ex.kind, MookKind::UndeadBomber);
    let start = at(&app, bomber);
    assert_eq!(cell(&app, bomber), (0, 10));
    let mut top = start;
    let mut time = 0.0;
    while app.world().get::<Lifted>(bomber).is_some() {
        top = at(&app, bomber);
        step_app(&mut app, PlayerInput::default());
        time += 1.0 / 60.0;
    }
    // 0.3 s of the first frames and 1 s of the rise with 56 px/s.
    assert!((1.25..1.4).contains(&time), "{time}");
    assert!((50.0..58.0).contains(&(top.y - start.y)), "{}", top - start);
    assert!(only::<Portal>(&mut app).is_none());
    let vel = app.world().get::<Mook>(bomber).unwrap().vel;
    let way = (hero - mouth).normalize_or_zero() * 300.0 + Vec2::new(0.0, 50.0);
    assert!(vel.distance(way) < 40.0, "{vel} {way}");
    assert!(app.world().get::<ThrownMook>(bomber).is_some());
    step_app(&mut app, PlayerInput::default());
    assert_eq!(cell(&app, bomber).1, 11);
    run_for(&mut app, 0.1, PlayerInput::default());
    let world = app.world_mut();
    let traces = world.query::<&BradeAfterimage>().iter(world).count();
    assert!(traces >= 4, "{traces}");
}

/// `Warlock.Damage` calls `WarlockPortal.DropUnit`.
#[test]
fn a_hit_on_the_warlock_drops_the_bomber() {
    for dies in [false, true] {
        let mut app = crypt();
        let (mook, _) = summon(&mut app, 200.0);
        let (_, bomber) = wait_for::<Lifted>(&mut app, 1.0).unwrap();
        run_for(&mut app, 0.6, PlayerInput::default());
        let height = at(&app, bomber).y;
        if dies {
            app.world_mut().despawn(mook);
        } else {
            hurt(&mut app, mook);
        }
        run_for(&mut app, 0.1, PlayerInput::default());
        assert!(app.world().get::<Lifted>(bomber).is_none());
        assert!(app.world().get::<ThrownMook>(bomber).is_none());
        assert!(at(&app, bomber).y < height, "dies: {dies}");
        run_for(&mut app, 0.6, PlayerInput::default());
        assert!(only::<Portal>(&mut app).is_none());
    }
}

/// `WarlockPortal.Update` compares `health` with `maxHealth`.
#[test]
fn a_hit_on_the_bomber_drops_him_and_closes_the_portal() {
    let mut app = crypt();
    summon(&mut app, 200.0);
    let (_, bomber) = wait_for::<Lifted>(&mut app, 1.0).unwrap();
    run_for(&mut app, 0.5, PlayerInput::default());
    hurt(&mut app, bomber);
    run_for(&mut app, 0.05, PlayerInput::default());
    assert!(app.world().get::<Lifted>(bomber).is_none());
    assert!(only::<Portal>(&mut app).is_none());
}

/// `Warlock.RunFiring` asks for `activePortal` and `waitingForProjectile`.
#[test]
fn a_warlock_has_one_spell_at_a_time() {
    let mut app = crypt();
    let feet = before_hero(&mut app, 250.0);
    warlock(&mut app, feet);
    let mut portals = 0;
    let mut open = false;
    for _ in 0..900 {
        step_app(&mut app, PlayerInput::default());
        let (spell, portal) = (only::<Spell>(&mut app), only::<Portal>(&mut app));
        assert!(spell.is_none() || portal.is_none());
        portals += usize::from(portal.is_some() && !open);
        open = portal.is_some();
        if app
            .world_mut()
            .query::<&PlayerLife>()
            .single(app.world())
            .unwrap()
            .dead
        {
            break;
        }
    }
    assert!(portals > 0);
}

/// `WarlockPortalProjectileGuided` with `PathAgent`: it does not see the hero
/// behind the wall and flies over it.
#[test]
fn the_spell_finds_the_way_around_a_wall() {
    let mut app = crypt();
    let hero = player_state(&mut app).0.x;
    let wall = crate::hanging::cell_of(hero) as usize + 8;
    for row in 1..7 {
        app.world_mut().resource_mut::<TerrainGrid>().cells[row][wall] = 13;
    }
    let (_, portal) = summon(&mut app, 240.0);
    let mouth = at(&app, portal);
    assert!(mouth.x < wall as f32 * 16.0, "{mouth}");
}

/// A frightened warlock runs, and forgets the spell.
#[test]
fn a_burning_warlock_casts_nothing() {
    let mut app = crypt();
    let feet = before_hero(&mut app, 200.0);
    let mook = warlock(&mut app, feet);
    run_for(&mut app, 0.6, PlayerInput::default());
    app.world_mut().get_mut::<MookExtra>(mook).unwrap().burning = 5.0;
    assert!(wait_for::<Spell>(&mut app, 2.0).is_none());
    assert!((at(&app, mook).x - feet.x).abs() > 30.0);
}
