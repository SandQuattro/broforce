//! Bodies on the ropes of `PredabroRope`: the victims of Brodator's knife and
//! the skinless mooks of Hell.

use super::*;
use crate::assets::{L1TerrainSprites, local_assets_dir};
use crate::doodads::{
    DoodadSprites, Mook, MookCorpse, MookExtra, MookKind, spawn_doodads, update_mook_corpses,
    update_mooks,
};
use crate::enemies::spawn_world_hazards_and_bosses;
use crate::hanging::{Rope, Strung, hang_victims, update_ropes};
use crate::level::{Doodad, LevelData, LevelMeta};

const BRODATOR: usize = 26;
const FLOOR: f32 = 8.0;

/// A bro under a ceiling in row `ceiling`, with the systems that move the bodies.
pub(super) fn hall(id: usize, ceiling: Option<usize>) -> App {
    let mut app = bro_app(id);
    if let Some(row) = ceiling {
        app.world_mut().resource_mut::<TerrainGrid>().cells[row].fill(1);
    }
    app.init_resource::<DoodadSprites>();
    app.add_systems(
        Update,
        (
            hang_victims,
            update_mooks,
            update_mook_corpses,
            update_ropes,
        )
            .chain()
            .after(crate::doodads::resolve_doodad_hits)
            .before(update_bullets),
    );
    run_for(&mut app, 0.1, PlayerInput::default());
    app
}

/// An enemy who is frozen in place `dx` px before the bro.
fn victim(app: &mut App, kind: MookKind, dx: f32) -> Entity {
    let at = player_state(app).0 + Vec2::new(dx, 0.0);
    let mook = spawn_mook(app, at, 1);
    let mut e = app.world_mut().entity_mut(mook);
    e.get_mut::<Mook>().unwrap().stun = 60.0;
    e.get_mut::<MookExtra>().unwrap().kind = kind;
    mook
}

/// A body on the floor `dx` px before the bro.
fn dead(app: &mut App, kind: MookKind, dx: f32) {
    let at = player_state(app).0 + Vec2::new(dx, SPRITE_OFFSET_Y);
    let corpse = MookCorpse {
        kind,
        headless: false,
        vel: Vec2::ZERO,
        life: 12.0,
        grounded: true,
        blow: Vec2::ZERO,
        hp: 0,
        time: 0.0,
        is_hurt: false,
        shock: default(),
    };
    let sprite = Sprite {
        rect: Some(Rect::new(160.0, 0.0, 192.0, 32.0)),
        ..default()
    };
    let tf = Transform::from_translation(at.extend(0.0));
    app.world_mut().spawn((corpse, sprite, tf));
}

pub(super) fn stab(app: &mut App) {
    let press = PlayerInput {
        melee_held: true,
        melee_just_pressed: true,
        ..Default::default()
    };
    step_app(app, press);
    run_for(app, 0.35, PlayerInput::default());
}

#[derive(Debug, PartialEq)]
struct Body {
    feet: Vec2,
    kind: MookKind,
    hangs: bool,
    cell: (usize, usize),
    vel: Vec2,
}

/// The only dead body.
fn body(app: &mut App) -> Body {
    let world = app.world_mut();
    let mut q = world.query::<(&Transform, &MookCorpse, Has<Strung>, &Sprite)>();
    let (tf, corpse, hangs, sprite) = q.single(world).unwrap();
    let corner = sprite.rect.unwrap().min / BODY_SIZE;
    Body {
        feet: tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y),
        kind: corpse.kind,
        hangs,
        cell: (corner.x as usize, corner.y as usize),
        vel: corpse.vel,
    }
}

fn ropes(app: &mut App) -> usize {
    let world = app.world_mut();
    world.query::<&Rope>().iter(world).count()
}

/// Brodator with a victim that hangs in reach of the knife.
fn hung() -> App {
    let mut app = hall(BRODATOR, Some(4));
    victim(&mut app, MookKind::Regular, 12.0);
    stab(&mut app);
    run_for(&mut app, 1.0, PlayerInput::default());
    assert!(body(&mut app).hangs);
    app
}

#[test]
fn brodator_skins_and_hangs_the_enemy_he_stabs_to_death() {
    let mut app = hall(BRODATOR, Some(7));
    victim(&mut app, MookKind::Regular, 12.0);
    let x = player_state(&mut app).0.x + 12.0;
    stab(&mut app);
    // The rope pulls him up at 200 px/s.
    let rising = body(&mut app);
    assert!(rising.hangs && rising.feet.y > FLOOR + 4.0, "{rising:?}");
    run_for(&mut app, 1.5, PlayerInput::default());

    let hanging = body(&mut app);
    assert_eq!(hanging.kind, MookKind::Skinless);
    assert_eq!(hanging.cell, (15, 0));
    // The rope is tied to the middle of the block above him.
    assert_eq!(hanging.feet.x, (x / TILE).round() * TILE);
    // 84 px up to the ceiling: 9 px of rope and up to 30 % of the way.
    let rope = 7.0 * TILE - 8.0 - 24.0 - hanging.feet.y;
    assert!((9.0..=9.0 + 84.0 * 0.3).contains(&rope), "{rope}");
    run_for(&mut app, 0.5, PlayerInput::default());
    assert_eq!(body(&mut app), hanging);
    assert_eq!(ropes(&mut app), 1);
}

#[test]
fn the_knife_hangs_a_body_that_lies_on_the_floor() {
    let mut app = hall(BRODATOR, Some(7));
    dead(&mut app, MookKind::Scout, 12.0);
    stab(&mut app);
    let hanging = body(&mut app);
    assert!(hanging.hangs && hanging.kind == MookKind::Skinless);
}

#[test]
fn an_enemy_who_lives_is_stabbed_before_a_body() {
    let mut app = hall(BRODATOR, Some(7));
    let tough = victim(&mut app, MookKind::Regular, 20.0);
    app.world_mut().get_mut::<MookExtra>(tough).unwrap().hp = 6;
    dead(&mut app, MookKind::Regular, 8.0);
    stab(&mut app);
    // One swing strikes once.
    assert_eq!(app.world().get::<MookExtra>(tough).unwrap().hp, 2);
    assert!(!body(&mut app).hangs);
}

#[test]
fn a_second_stab_cuts_the_body_down_for_good() {
    let mut app = hung();
    let hung_at = body(&mut app).feet;
    let press = PlayerInput {
        melee_held: true,
        melee_just_pressed: true,
        ..Default::default()
    };
    step_app(&mut app, press);
    let mut fastest = Vec2::ZERO;
    for _ in 0..90 {
        step_app(&mut app, PlayerInput::default());
        fastest = fastest.max(body(&mut app).vel);
    }
    // `PerformKnifeMeleeAttack` knocks him away with (200, 500), and `Knock`
    // lets 400 px/s upwards through.
    assert!(fastest.x > 190.0 && fastest.y > 350.0, "{fastest}");
    let fallen = body(&mut app);
    assert!(
        !fallen.hangs && fallen.feet.x > hung_at.x + 16.0,
        "{fallen:?}"
    );
    assert_eq!(fallen.feet.y, FLOOR);
    assert_eq!(ropes(&mut app), 1, "the cut rope stays");

    // A skinned body cannot be skinned again.
    let world = app.world_mut();
    let mut q = world.query_filtered::<&mut Transform, With<MookCorpse>>();
    q.single_mut(world).unwrap().translation.x = 60.0;
    stab(&mut app);
    assert!(!body(&mut app).hangs);
}

#[test]
fn only_brodator_hangs_enemies_and_only_those_with_a_skin_to_take() {
    for (id, kind, hangs) in [
        (0, MookKind::Regular, false),
        (BRODATOR, MookKind::BigGuy, false),
        (BRODATOR, MookKind::Dog, false),
        (BRODATOR, MookKind::Bazooka, true),
        (BRODATOR, MookKind::Grenadier, true),
        (BRODATOR, MookKind::RiotShield, true),
    ] {
        let mut app = hall(id, Some(7));
        let mook = victim(&mut app, kind, 12.0);
        app.world_mut().get_mut::<Mook>(mook).unwrap().facing = 1.0;
        stab(&mut app);
        let got = body(&mut app);
        assert_eq!(got.hangs, hangs, "bro {id}, {kind:?}");
        let kind_after = if hangs { MookKind::Skinless } else { kind };
        assert_eq!(got.kind, kind_after);
    }
}

#[test]
fn a_victim_under_the_open_sky_is_skinned_and_falls() {
    let mut app = hall(BRODATOR, None);
    victim(&mut app, MookKind::Regular, 12.0);
    stab(&mut app);
    run_for(&mut app, 1.5, PlayerInput::default());
    let fallen = body(&mut app);
    assert_eq!((fallen.kind, fallen.hangs), (MookKind::Skinless, false));
    assert_eq!(fallen.feet.y, FLOOR);
    assert_eq!(ropes(&mut app), 0);
}

#[test]
fn the_rope_goes_with_its_block() {
    let mut app = hung();
    let col = (body(&mut app).feet.x / TILE).round() as usize;
    app.world_mut().resource_mut::<TerrainGrid>().cells[4][col] = 0;
    run_for(&mut app, 1.0, PlayerInput::default());
    assert_eq!(ropes(&mut app), 0);
    let fallen = body(&mut app);
    assert_eq!((fallen.hangs, fallen.feet.y), (false, FLOOR));
}

#[test]
fn shots_and_blasts_bring_a_body_down() {
    let shot = |app: &mut App| {
        let at = body(app).feet + Vec2::new(-20.0, 8.0);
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
            Transform::from_xyz(at.x, at.y, 0.0),
        ));
    };
    let blast = |app: &mut App| {
        let pos = body(app).feet + Vec2::new(-48.0, 8.0);
        app.world_mut().write_message(Explosion {
            pos,
            radius: 40.0,
            damage: 1,
            units: UnitBlast::new(52.0, 40.0, 200.0, 300.0),
            ..default()
        });
    };
    let hits: [&dyn Fn(&mut App); 2] = [&shot, &blast];
    for hit in hits {
        let mut app = hung();
        let x = body(&mut app).feet.x;
        hit(&mut app);
        run_for(&mut app, 0.3, PlayerInput::default());
        let struck = body(&mut app);
        assert!(!struck.hangs && struck.feet.x > x, "{struck:?}");
        assert!(bullets(&mut app).is_empty());
        assert_eq!(ropes(&mut app), 1);
    }
}

#[test]
fn a_hanging_body_frightens_the_enemies_below() {
    let mut app = hung();
    let feet = body(&mut app).feet;
    let near = spawn_mook(&mut app, Vec2::new(feet.x + 40.0, FLOOR), 1);
    let far = spawn_mook(&mut app, Vec2::new(feet.x + 90.0, FLOOR), 1);
    run_for(&mut app, 0.6, PlayerInput::default());
    let fear = |mook| app.world().get::<MookExtra>(mook).unwrap();
    assert!(fear(near).panic > 3.0);
    assert_eq!(fear(near).panic_dir, 1.0);
    assert_eq!(fear(far).panic, 0.0);
}

/// Places one doodad of a level into the hall.
pub(super) fn furnish(app: &mut App, theme: u8, doodad: Doodad) {
    furnish_all(app, theme, vec![doodad]);
}

pub(super) fn furnish_all(app: &mut App, theme: u8, doodads: Vec<Doodad>) {
    let grid = app.world().resource::<TerrainGrid>();
    let level = LevelData {
        width: grid.width,
        height: grid.height,
        spawn_tile: (3, 1),
        meta: LevelMeta { theme, ..default() },
        fg_lines: vec![],
        bg_lines: vec![],
        raw_terrain: grid.cells.clone(),
        raw_back: grid.back.clone(),
        doodads,
        triggers: vec![],
        ..default()
    };
    let grid = TerrainGrid::from_level(&level);
    let art = L1TerrainSprites::load(&local_assets_dir(), &mut Assets::default());
    let world = app.world_mut();
    let sprites = DoodadSprites::default();
    spawn_doodads(&mut world.commands(), &sprites, &art, &grid, &level);
    world.flush();
    app.insert_resource(grid);
    app.insert_resource(level);
}

/// The same for the traps and turrets.
pub(super) fn set_trap(app: &mut App, theme: u8, doodad: Doodad) {
    furnish(app, theme, doodad);
    let world = app.world_mut();
    world.resource_scope(|world, level: Mut<LevelData>| {
        world.resource_scope(|world, grid: Mut<TerrainGrid>| {
            let sprites = DoodadSprites::default();
            let commands = &mut world.commands();
            spawn_world_hazards_and_bosses(commands, &sprites, None, &grid, &level);
        });
    });
    world.flush();
}

/// `level_hell1`: a skinless mook over a pit.
fn pit(theme: u8, (x, y): (i32, i32)) -> App {
    let mut app = hall(0, Some(8));
    let (dtype, variation) = (5, 12);
    let mook = Doodad {
        x,
        y,
        dtype,
        variation,
    };
    furnish(&mut app, theme, mook);
    app
}

fn mook(app: &mut App) -> (Entity, Vec2, bool) {
    let world = app.world_mut();
    let mut q = world.query::<(Entity, &Transform, &Mook, Has<Strung>)>();
    let (entity, tf, _, hangs) = q.single(world).unwrap();
    let feet = tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
    (entity, feet, hangs)
}

#[test]
fn a_skinless_mook_over_a_pit_of_hell_hangs_alive() {
    let mut app = pit(4, (12, 4));
    run_for(&mut app, 1.5, PlayerInput::default());
    let (entity, feet, hangs) = mook(&mut app);
    assert!(hangs && feet.x == 12.0 * TILE, "{feet}");
    assert!(
        feet.y <= 8.0 * TILE - 8.0 - 9.0 - 24.0 && feet.y > 60.0,
        "{feet}"
    );

    // He struggles: the frames 15 to 18 of his sheet.
    let mut cells = std::collections::BTreeSet::new();
    for _ in 0..600 {
        step_app(&mut app, PlayerInput::default());
        let rect = app.world().get::<Sprite>(entity).unwrap().rect.unwrap();
        cells.insert((rect.min / BODY_SIZE).as_ivec2().to_array());
    }
    let all: Vec<_> = cells.into_iter().collect();
    assert_eq!(all, [[15, 0], [16, 0], [17, 0], [18, 0]]);

    // He survives a shot and falls.
    app.world_mut().get_mut::<MookExtra>(entity).unwrap().hp -= 1;
    run_for(&mut app, 1.0, PlayerInput::default());
    let (_, feet, hangs) = mook(&mut app);
    assert_eq!((hangs, feet.y), (false, FLOOR));
}

#[test]
fn a_skinless_mook_near_the_ground_stands() {
    let mut app = pit(4, (12, 2));
    run_for(&mut app, 0.5, PlayerInput::default());
    let (_, feet, hangs) = mook(&mut app);
    assert_eq!((hangs, feet.y), (false, FLOOR));
}
