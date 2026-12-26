//! Primary attack of Indiana Brones (`IndianaBrones.RunGun`, `UseWhip`, and
//! `DrawWhip`).

use super::bros::press_melee;
use super::*;
use bevy::sprite::SpriteImageMode;

const BODY: usize = 0;
const ARMLESS: usize = 1;
const WAVE: usize = 2;
const ROPE: usize = 3;

/// Indiana on a long floor, with a different handle for each of his sheets.
fn whip_app(facing: f32) -> (App, [Handle<Image>; 4]) {
    let mut app = bro_app(12);
    let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
    grid.width = 60;
    for row in &mut grid.cells {
        row.resize(60, 0);
    }
    for row in &mut grid.back {
        row.resize(60, 0);
    }
    grid.cells[0].fill(2);
    let hp = TerrainHealth::from_grid(&grid);
    app.insert_resource(hp);
    let images = Assets::<Image>::default();
    let sheets = std::array::from_fn(|_| images.reserve_handle());
    let mut sprites = app.world_mut().resource_mut::<PlayerSprites>();
    sprites.body = sheets[BODY].clone();
    sprites.extra = vec![sheets[ARMLESS].clone()];
    sprites.special = Some(sheets[WAVE].clone());
    sprites.alt_special = Some(sheets[ROPE].clone());
    app.world_mut().spawn((
        IndianaWhipVisual,
        Sprite::default(),
        Transform::default(),
        Visibility::Hidden,
    ));
    let world = app.world_mut();
    let (mut player, mut tf, mut sprite) = world
        .query::<(&mut Player, &mut Transform, &mut Sprite)>()
        .single_mut(world)
        .unwrap();
    player.facing = facing;
    tf.translation.x = 400.0;
    sprite.image = sheets[BODY].clone();
    run_for(&mut app, 0.1, PlayerInput::default());
    app.world_mut().resource_mut::<Messages<Sfx>>().clear();
    app.world_mut().resource_mut::<Messages<VfxEvent>>().clear();
    (app, sheets)
}

fn press_fire() -> PlayerInput {
    PlayerInput {
        fire_held: true,
        fire_just_pressed: true,
        ..Default::default()
    }
}

/// Steps while the hero winds the whip up; `Extending` is its end.
fn wind_up(app: &mut App, until_extending: bool) {
    step_app(app, press_fire());
    for _ in 0..30 {
        let b = buffs(app);
        if b.whip_phase != WhipPhase::Windup || until_extending && b.whip_gun_frame <= 2 {
            return;
        }
        step_app(app, PlayerInput::default());
    }
    panic!("the whip does not crack");
}

fn whip_visual(app: &mut App) -> (Sprite, Transform, bool) {
    let world = app.world_mut();
    let (sprite, tf, vis) = world
        .query_filtered::<(&Sprite, &Transform, &Visibility), With<IndianaWhipVisual>>()
        .single(world)
        .unwrap();
    (sprite.clone(), *tf, *vis != Visibility::Hidden)
}

fn body_sheet(app: &mut App) -> Handle<Image> {
    let world = app.world_mut();
    world
        .query_filtered::<&Sprite, With<Player>>()
        .single(world)
        .unwrap()
        .image
        .clone()
}

fn sounds(app: &mut App) -> Vec<Sfx> {
    app.world_mut()
        .resource_mut::<Messages<Sfx>>()
        .drain()
        .collect()
}

/// The puffs shown so far: where, and whether they are large.
fn pops(app: &mut App) -> Vec<(Vec2, bool)> {
    app.world_mut()
        .resource_mut::<Messages<VfxEvent>>()
        .drain()
        .filter_map(|ev| match ev {
            VfxEvent::ProjectilePop { pos, large } => Some((pos, large)),
            _ => None,
        })
        .collect()
}

/// `SetWhipSprite` and `StartKnifeMelee` show the torso on the gun sheet, so the
/// body wears `materialArmless`: only the legs.
#[test]
fn the_whip_and_the_pickaxe_replace_the_torso_of_the_body() {
    for input in [press_fire(), press_melee()] {
        let (mut app, sheets) = whip_app(1.0);
        assert_eq!(body_sheet(&mut app), sheets[BODY]);
        step_app(&mut app, input);
        step_app(&mut app, PlayerInput::default());
        assert_eq!(body_sheet(&mut app), sheets[ARMLESS]);
        run_for(&mut app, 0.6, PlayerInput::default());
        assert_eq!(body_sheet(&mut app), sheets[BODY]);
    }
}

/// `DrawWhip` while `Extending`: the end of `indierope` grows from (2, 9) by
/// `t * 3 * 1280` px, in front of the hero, mirrored to the left.
#[test]
fn the_waving_whip_grows_from_the_hand() {
    for facing in [1.0, -1.0] {
        let (mut app, sheets) = whip_app(facing);
        wind_up(&mut app, true);
        let feet = player_state(&mut app).0;
        let (sprite, tf, shown) = whip_visual(&mut app);
        assert!(shown);
        assert_eq!(sprite.image, sheets[WAVE]);
        let len = (0.02 + 3.0 / 60.0) * 1280.0;
        let size = sprite.custom_size.unwrap();
        assert!((size - Vec2::new(len, 8.0)).length() < 0.1, "{size:?}");
        let rect = sprite.rect.unwrap();
        assert!((rect.min.x - (128.0 - len)).abs() < 0.1, "{rect:?}");
        assert_eq!((rect.max.x, rect.height()), (128.0, 8.0));
        assert_eq!(sprite.flip_x, facing < 0.0);
        assert!(tf.rotation.to_axis_angle().1.abs() < 1e-3, "{tf:?}");
        let mid = feet + Vec2::new(facing * (2.0 + len * 0.5), 9.0);
        let at = tf.translation.truncate();
        assert!((at - mid).length() < 0.1, "{at:?} must be {mid:?}");
        assert!(tf.translation.z > Z_PLAYER + 0.1, "in front of the torso");
    }
}

/// `UseWhip` leaves the taut `Whip` line (2 px) and `whipHitPuff` at its end
/// for 0.05 s. The whip is 128 px long.
#[test]
fn the_crack_draws_a_taut_rope_with_a_puff_at_its_end() {
    for facing in [1.0, -1.0] {
        let (mut app, sheets) = whip_app(facing);
        wind_up(&mut app, false);
        let origin = player_state(&mut app).0 + Vec2::Y * 8.0;
        let end = origin + Vec2::X * facing * 128.0;
        let hit = buffs(&app).whip_hit_point;
        assert!((hit - end).length() < 0.1, "{hit:?} must be {end:?}");
        assert_eq!(pops(&mut app), [(hit, false)]);

        let (sprite, tf, shown) = whip_visual(&mut app);
        assert!(shown);
        assert_eq!(sprite.image, sheets[ROPE]);
        assert_eq!((sprite.rect, sprite.flip_x), (None, false));
        let size = sprite.custom_size.unwrap();
        assert!((size - Vec2::new(128.0, 2.0)).length() < 0.1, "{size:?}");
        assert!(matches!(
            sprite.image_mode,
            SpriteImageMode::Tiled { tile_x: true, stretch_value, .. } if stretch_value == 0.5
        ));
        let mid = (origin + end) * 0.5;
        assert!((tf.translation.truncate() - mid).length() < 0.1);

        run_for(&mut app, 0.07, PlayerInput::default());
        assert!(!whip_visual(&mut app).2, "the rope is gone after 0.05 s");
    }
}

/// `DrawWhip` casts the ray again in each frame, so the end of the whip moves
/// with the hero.
#[test]
fn the_end_of_the_whip_follows_the_hero() {
    let (mut app, _) = whip_app(1.0);
    let run = PlayerInput {
        move_x: 1.0,
        ..Default::default()
    };
    run_for(&mut app, 0.3, run);
    step_app(
        &mut app,
        PlayerInput {
            move_x: 1.0,
            ..press_fire()
        },
    );
    while buffs(&app).whip_phase == WhipPhase::Windup {
        step_app(&mut app, run);
    }
    let reach = buffs(&app).whip_hit_point.x - player_state(&mut app).0.x;
    assert!((reach - 128.0).abs() < 2.5, "{reach}");
}

/// `Map.WhipUnits`: 5 damage to every unit once. The strength grows with the
/// distance, and decides about the shake and the puff on the victim.
#[test]
fn the_tip_of_the_whip_hits_the_hardest() {
    // Distance of the enemy, shake, and size of the puff on it.
    for (dist, shake, puff) in [
        (30.0, 0.0, None),
        (85.0, 0.2, Some(false)),
        (120.0, 0.5, Some(true)),
    ] {
        let (mut app, _) = whip_app(1.0);
        let feet = player_state(&mut app).0;
        let enemy = spawn_mook(&mut app, feet + Vec2::X * dist, 40);
        step_app(&mut app, PlayerInput::default());
        app.insert_resource(crate::vfx::CameraShake::default());
        wind_up(&mut app, false);
        let trauma = app.world().resource::<crate::vfx::CameraShake>().trauma;
        assert!((trauma - shake).abs() < 1e-3, "{dist}: {trauma}");
        let on_enemy: Vec<bool> = pops(&mut app)
            .into_iter()
            .filter(|(pos, _)| (pos.x - feet.x - dist).abs() < 3.0)
            .map(|(_, large)| large)
            .collect();
        assert_eq!(on_enemy, Vec::from_iter(puff), "{dist}");
        run_for(&mut app, 0.3, PlayerInput::default());
        let hp = app
            .world()
            .get::<crate::doodads::MookExtra>(enemy)
            .unwrap()
            .hp;
        assert_eq!(hp, 35, "{dist}");
    }
}

/// `UseWhip` damages the ground only when the whip hits no unit.
#[test]
fn a_victim_saves_the_wall_behind_it() {
    for has_victim in [false, true] {
        let (mut app, _) = whip_app(1.0);
        let feet = player_state(&mut app).0;
        const COL: usize = 30;
        app.world_mut().resource_mut::<TerrainGrid>().cells[1][COL] = 2;
        app.world_mut().resource_mut::<TerrainHealth>().hp[1][COL] = 40;
        if has_victim {
            spawn_mook(&mut app, feet + Vec2::X * 40.0, 40);
        }
        step_app(&mut app, PlayerInput::default());
        wind_up(&mut app, false);
        let hp = app.world().resource::<TerrainHealth>().hp[1][COL];
        assert_eq!(hp, if has_victim { 40 } else { 38 });
        let trauma = app.world().resource::<crate::vfx::CameraShake>().trauma;
        assert_eq!(trauma, 0.0);
    }
}

/// `Map.HitProjectiles` reaches only `isDamageable` missiles and shells.
#[test]
fn the_whip_lets_bullets_through() {
    let (mut app, _) = whip_app(1.0);
    let feet = player_state(&mut app).0;
    let bullet = app
        .world_mut()
        .spawn((
            crate::doodads::EnemyBullet {
                vel: Vec2::new(-1.0, 0.0),
                life: 5.0,
            },
            Transform::from_xyz(feet.x + 60.0, feet.y + 8.0, Z_BULLET),
        ))
        .id();
    wind_up(&mut app, false);
    run_for(&mut app, 0.2, PlayerInput::default());
    assert!(app.world().get_entity(bullet).is_ok());
    assert!(bullets(&mut app).is_empty());
}

/// `UseFire`: `specialAttackSounds`; `UseWhip`: `special2Sounds` with
/// `attack2Sounds` or `missSounds`.
#[test]
fn the_whip_sounds_when_it_cracks() {
    let crack = |victim: Option<f32>| {
        let (mut app, _) = whip_app(1.0);
        let feet = player_state(&mut app).0;
        if let Some(dist) = victim {
            spawn_mook(&mut app, feet + Vec2::X * dist, 10_000);
        }
        step_app(&mut app, PlayerInput::default());
        sounds(&mut app);
        step_app(&mut app, press_fire());
        assert_eq!(sounds(&mut app), [Sfx::WhipSwing]);
        let mut heard = Vec::new();
        while buffs(&app).whip_phase == WhipPhase::Windup {
            assert_eq!(heard, [], "silent until the crack");
            step_app(&mut app, PlayerInput::default());
            heard = sounds(&mut app);
        }
        heard.retain(|s| {
            matches!(
                s,
                Sfx::BroSpecial2 | Sfx::Whip | Sfx::WhipTip | Sfx::WhipTipSoft | Sfx::BroMiss
            )
        });
        heard
    };
    assert_eq!(crack(None), [Sfx::BroSpecial2, Sfx::BroMiss]);
    assert_eq!(crack(Some(30.0)), [Sfx::BroSpecial2, Sfx::Whip]);
    assert_eq!(
        crack(Some(85.0)),
        [Sfx::BroSpecial2, Sfx::Whip, Sfx::WhipTipSoft]
    );
    assert_eq!(
        crack(Some(120.0)),
        [Sfx::BroSpecial2, Sfx::Whip, Sfx::WhipTip]
    );
}

/// `UseFire`: the second crack within 0.133 s after the first one skips two
/// frames.
#[test]
fn a_quick_second_crack_is_shorter() {
    for (pause, frame) in [(0.05, 6), (0.3, 8)] {
        let (mut app, _) = whip_app(1.0);
        wind_up(&mut app, false);
        run_for(&mut app, pause, PlayerInput::default());
        step_app(&mut app, press_fire());
        assert_eq!(buffs(&app).whip_gun_frame, frame, "{pause}");
    }
}
