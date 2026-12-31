//! The fight with Satan (`SatanMiniboss`).

use super::hanging::hall;
use super::*;
use crate::beefy_satan::{Plan, Satan, fight_satan, spawn_satan, strike_satan};
use crate::doodads::update_enemy_bullets;
use crate::final_bosses::FinalBossSprites;
use crate::fireballs::Fireball;
use crate::flame_worm::FlameWorm;
use crate::force_field::{ForceField, draw_fields, grow_fields, raise_field, strike_fields};
use crate::health_bar::{HealthBar, HealthGauge, update_health_bar};
use crate::level::BiomeTheme;
use crate::parallax::ParallaxCamera;
use crate::player::bros::ground_wave::{ExplosionGroundWave, WaveKind, spawn_ground_wave};
use crate::player::bros::spawn_strike;
use crate::save::{GameMode, GameSettings};
use crate::triggers::{LetterBox, LevelCue, TriggerRuntime};
use crate::weather::{Sky, Weather};

/// A hall in which the hero stands at 48.
fn cave() -> App {
    let mut app = hall(0, None);
    let strikes = strike_fields
        .after(crate::doodads::resolve_doodad_hits)
        .before(update_bullets);
    app.add_systems(Update, strikes);
    let blows = (grow_fields, draw_fields, update_enemy_bullets).chain();
    app.add_systems(Update, blows.after(update_ground_waves));
    app
}

fn wait(app: &mut App, seconds: f32) {
    run_for(app, seconds, PlayerInput::default());
}

fn is_dead(app: &mut App) -> bool {
    let world = app.world_mut();
    world.query::<&PlayerLife>().single(world).unwrap().dead
}

fn is_solid(app: &App, col: i32) -> bool {
    app.world().resource::<TerrainGrid>().is_solid(col, 0)
}

fn smash(app: &mut App, range: f32) {
    let commands = &mut app.world_mut().commands();
    let at = Vec2::new(112.0, 8.0);
    spawn_ground_wave(commands, WaveKind::Satan, at, range, true, true);
    app.world_mut().flush();
}

/// `ExplosionGroundWave` with a `playerNum` below 0.
#[test]
fn his_wave_digs_and_kills_the_hero_but_no_enemies() {
    let mut app = cave();
    let mook = spawn_mook(&mut app, Vec2::new(144.0, 8.0), 1);
    smash(&mut app, 48.0);
    // Two poofs at once on every side.
    wait(&mut app, 0.1);
    assert!(app.world().get_entity(mook).is_ok());
    assert!(!is_solid(&app, 5) && !is_solid(&app, 9) && is_solid(&app, 4));
    wait(&mut app, 0.5);
    assert!(!is_solid(&app, 4) && is_solid(&app, 3));
    assert!(!is_dead(&mut app));

    let mut app = cave();
    smash(&mut app, 96.0);
    wait(&mut app, 0.3);
    assert!(is_dead(&mut app));
}

#[test]
fn a_jump_saves_from_his_wave() {
    let mut app = cave();
    smash(&mut app, 96.0);
    let jump = PlayerInput {
        jump_held: true,
        jump_just_pressed: true,
        jump_button_just_pressed: true,
        ..Default::default()
    };
    run_for(&mut app, 0.4, jump);
    assert!(!is_dead(&mut app));
}

fn shield(app: &mut App, at: Vec2) -> Entity {
    let commands = &mut app.world_mut().commands();
    let field = raise_field(commands, None, at, ForceField::shield());
    app.world_mut().flush();
    field
}

fn strike(app: &mut App, at: Vec2, damage: i32) {
    let commands = &mut app.world_mut().commands();
    spawn_strike(commands, "", at, Vec2::splat(2.0), damage, 9, Vec2::ZERO);
    wait(app, 0.02);
}

fn field(app: &App, entity: Entity) -> Option<&ForceField> {
    app.world().get::<ForceField>(entity)
}

/// `damageDelay` of 1 s.
#[test]
fn his_field_pushes_away_and_then_kills() {
    let mut app = cave();
    shield(&mut app, Vec2::new(70.0, 24.0));
    wait(&mut app, 0.4);
    assert!(player_state(&mut app).0.x < 42.0);
    assert!(!is_dead(&mut app));

    let mut app = cave();
    let field = shield(&mut app, Vec2::new(120.0, 24.0));
    app.world_mut().get_mut::<ForceField>(field).unwrap().grow = 1.5;
    wait(&mut app, 0.9);
    assert!(!is_dead(&mut app));
    wait(&mut app, 0.5);
    assert!(is_dead(&mut app));
}

/// `DamageGroundLocal` reaches half of `59 * scale + 6`.
#[test]
fn his_field_eats_the_ground_inside_it() {
    let mut app = cave();
    let field = shield(&mut app, Vec2::new(160.0, 24.0));
    wait(&mut app, 0.1);
    assert!(!is_solid(&app, 10) && !is_solid(&app, 9) && is_solid(&app, 8));
    // 0.8 -> 1.4 in 0.9 s, and 2.4 after 3 s more.
    wait(&mut app, 3.8);
    assert!(!is_solid(&app, 6) && is_solid(&app, 5));
    assert!((self::field(&app, field).unwrap().scale() - 2.4).abs() < 0.05);
}

/// `Damage`: the first blows do nothing, and later 20 are enough.
#[test]
fn blows_break_his_field() {
    let mut app = cave();
    let at = Vec2::new(200.0, 40.0);
    let field = shield(&mut app, at);
    strike(&mut app, at, 50);
    wait(&mut app, 1.0);
    strike(&mut app, at + Vec2::new(60.0, 0.0), 50);
    strike(&mut app, at, 19);
    assert!(!self::field(&app, field).unwrap().is_broken());
    strike(&mut app, at, 1);
    assert!(self::field(&app, field).unwrap().is_broken());
    wait(&mut app, 0.9);
    assert!(self::field(&app, field).is_some());
    wait(&mut app, 0.2);
    assert!(self::field(&app, field).is_none());
}

/// The top of the ground in [`arena`].
const GROUND: f32 = 72.0;

/// A wide cave with Satan in the picture. The hero stands on a rock at 48, over
/// the waves and the balls of fire.
fn arena(x: f32) -> App {
    let mut app = cave();
    let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
    (grid.width, grid.height) = (40, 30);
    grid.cells = vec![vec![0; 40]; 30];
    grid.back = vec![vec![0; 40]; 30];
    for row in &mut grid.cells[..5] {
        row.fill(2);
    }
    grid.cells[12][1..5].fill(2);
    let health = TerrainHealth::from_grid(&grid);
    app.insert_resource(health);
    place_hero(&mut app, Vec2::new(48.0, 200.0));
    app.init_resource::<FinalBossSprites>();
    app.init_resource::<TriggerRuntime>();
    app.insert_resource(Weather::new(BiomeTheme::Hell, &Default::default()));
    app.add_message::<LevelCue>();
    let camera = Transform::from_xyz(200.0, 150.0, 0.0);
    app.world_mut().spawn((ParallaxCamera, camera));
    let strikes = strike_satan
        .after(crate::doodads::resolve_doodad_hits)
        .before(strike_fields);
    app.add_systems(Update, strikes);
    app.add_systems(
        Update,
        (fight_satan, update_health_bar)
            .chain()
            .after(update_bullets)
            .before(grow_fields),
    );
    let commands = &mut app.world_mut().commands();
    spawn_satan(commands, Handle::default(), Vec2::new(x, GROUND));
    app.world_mut().flush();
    app
}

pub(super) fn place_hero(app: &mut App, feet: Vec2) {
    let world = app.world_mut();
    let mut heroes = world.query_filtered::<&mut Transform, With<Player>>();
    let mut tf = heroes.single_mut(world).unwrap();
    (tf.translation.x, tf.translation.y) = (feet.x, feet.y + SPRITE_OFFSET_Y);
}

/// The fight goes on: a blow has ended his rise. He takes up `plan` first.
fn fight(x: f32, plan: Plan) -> App {
    let mut app = arena(x);
    strike(&mut app, Vec2::new(x, GROUND + 13.0), 1);
    wait(&mut app, 0.1);
    satan(&mut app).0.plan = plan;
    app
}

/// Satan, his feet, and the cell of his sheet.
fn satan(app: &mut App) -> (Mut<'_, Satan>, Vec2, (usize, usize)) {
    let world = app.world_mut();
    let mut all = world.query::<(&mut Satan, &Transform, &Sprite)>();
    let (satan, tf, sprite) = all.single_mut(world).unwrap();
    let cell = sprite.rect.unwrap().min / 64.0;
    let feet = tf.translation.truncate() - Vec2::new(0.0, 32.0);
    (satan, feet, (cell.x as usize, cell.y as usize))
}

fn count<T: Component>(app: &mut App) -> usize {
    let world = app.world_mut();
    world.query::<&T>().iter(world).count()
}

/// His sounds with the tenths of a second at which they start.
fn listen(app: &mut App, seconds: f32) -> Vec<(i32, Sfx)> {
    let mut heard = vec![];
    app.world_mut().resource_mut::<Messages<Sfx>>().clear();
    for frame in 1..=(seconds * 60.0) as usize {
        wait(app, 1.0 / 60.0);
        let mut sounds = app.world_mut().resource_mut::<Messages<Sfx>>();
        let sounds = sounds.drain().filter(|&sound| {
            (Sfx::SatanShot as usize..=Sfx::BassDrop as usize).contains(&(sound as usize))
                || matches!(sound, Sfx::SatanLaugh | Sfx::SatanDeath)
        });
        heard.extend(sounds.map(|sound| ((frame as f32 / 6.0).round() as i32, sound)));
    }
    heard
}

/// `AnimateIdle`: `revealDelay` of 1 s, and 32 frames.
#[test]
fn satan_rises_when_he_is_in_the_picture() {
    let mut app = arena(200.0);
    let look = |app: &mut App, x: f32| {
        let world = app.world_mut();
        let mut cameras = world.query_filtered::<&mut Transform, With<ParallaxCamera>>();
        cameras.single_mut(world).unwrap().translation.x = x;
    };
    look(&mut app, 800.0);
    wait(&mut app, 2.0);
    assert_eq!(satan(&mut app).2, (0, 6));
    look(&mut app, 200.0);
    let expected = [
        (12, Sfx::BassDrop),
        (14, Sfx::SatanArm),
        (17, Sfx::SatanStomp),
        (21, Sfx::SatanArm),
        (24, Sfx::SatanStomp),
        (37, Sfx::SatanGreet),
    ];
    assert_eq!(listen(&mut app, 3.8), expected);
}

/// `Jump`, `PressDown`, and `Land`.
#[test]
fn he_leaps_at_the_hero_and_smashes_the_ground() {
    let mut app = fight(248.0, Plan::Jumping);
    let mut top = 0.0_f32;
    let mut frames = 0;
    for frame in 0.. {
        wait(&mut app, 1.0 / 60.0);
        if count::<ExplosionGroundWave>(&mut app) > 0 {
            break;
        }
        assert!(frame < 300);
        top = top.max(satan(&mut app).1.y - GROUND);
        if top > 0.0 {
            frames += 1;
        }
    }
    // 0.43 s of the way of 208 px that takes 0.6 s, a pause of 0.3 s, and the fall
    // at up to 60 px/s.
    let (_, feet, _) = satan(&mut app);
    assert!((feet.x - 85.0).abs() < 6.0, "{feet}");
    // The hero is higher: `jumpTime` is longer by the way up.
    assert!((100.0..114.0).contains(&top), "{top}");
    assert!((55..65).contains(&frames), "{frames}");
    // 10 frames of getting up, and the ground is gone.
    assert_eq!(satan(&mut app).2, (0, 7));
    wait(&mut app, 0.1);
    assert!(!app.world().resource::<TerrainGrid>().is_solid(6, 4));
}

/// `SatanMiniboss.Blind` halves the 9 s.
#[test]
fn a_flash_keeps_him_from_his_leaps() {
    let leaps_after = |reach: Option<f32>| {
        let mut app = fight(248.0, Plan::Jumping);
        if let Some(reach) = reach {
            let pos = Vec2::new(248.0 + 40.0, GROUND + 13.0);
            app.world_mut()
                .write_message(crate::doodads::BlindPulse { pos, reach });
        }
        let sounds = listen(&mut app, 6.5);
        let leap = sounds.iter().find(|sound| sound.1 == Sfx::SatanJump);
        leap.unwrap().0
    };
    let usual = leaps_after(None);
    assert_eq!(leaps_after(Some(31.0)), usual, "he is 8 px wide");
    let late = leaps_after(Some(33.0)) - usual;
    // The first wait is dropped with the rest of his plans.
    assert!((40..=45).contains(&late), "{late}");
}

/// `SatanBossPattern.Blasting`: two balls at a time, twice, and then the field.
#[test]
fn he_breathes_balls_of_fire() {
    let mut app = fight(248.0, Plan::Blasting);
    let mut thrown = vec![];
    let mut seen = std::collections::HashSet::new();
    for frame in 0..(5 * 60) {
        wait(&mut app, 1.0 / 60.0);
        let world = app.world_mut();
        let mut balls = world.query_filtered::<(Entity, &Transform), With<Fireball>>();
        for (ball, tf) in balls.iter(world) {
            if seen.insert(ball) {
                thrown.push((frame, tf.translation.truncate()));
            }
        }
        if count::<ForceField>(&mut app) > 0 {
            break;
        }
    }
    let gaps: Vec<_> = thrown.windows(2).map(|w| w[1].0 - w[0].0).collect();
    assert!(
        (23..=25).contains(&gaps[0]) && gaps[0] == gaps[2],
        "{gaps:?}"
    );
    // The pauses of 0.3, 0.1, and 0.4 s.
    assert!((75..90).contains(&gaps[1]), "{gaps:?}");
    let from = Vec2::new(248.0 - 30.0, GROUND + 21.0);
    assert!(thrown[0].1.distance(from) < 6.0, "{:?}", thrown[0]);
    assert_eq!((thrown.len(), count::<ForceField>(&mut app)), (4, 1));
}

/// `AnimateForceField`, `ForceFieldDown`, and `Stun`.
#[test]
fn his_field_covers_him_and_its_end_stuns_him() {
    let mut app = fight(248.0, Plan::Shielded);
    wait(&mut app, 1.0);
    let health = satan(&mut app).0.health();
    let mut falls = vec![];
    let mut seen = std::collections::HashSet::new();
    for _ in 0..(4 * 60) {
        wait(&mut app, 1.0 / 60.0);
        let world = app.world_mut();
        let mut balls = world.query_filtered::<(Entity, &Transform), With<Fireball>>();
        for (ball, tf) in balls.iter(world) {
            if seen.insert(ball) {
                falls.push(tf.translation.truncate());
            }
        }
    }
    // The hero at (48, 200) turns into (56, 200) or (56, 216): the balls fall
    // from 325 px to the left, and then from the right.
    let xs: Vec<i32> = falls.iter().map(|at| at.x.round() as i32).collect();
    let expected = [-315, -267, -219, 427, 379, 331];
    assert_eq!(xs.len(), expected.len(), "{xs:?}");
    for (x, expected) in xs.iter().zip(expected) {
        assert!((x - expected).abs() < 6, "{xs:?}");
    }
    let (_, feet, _) = satan(&mut app);
    assert!((feet.y - GROUND - 30.0).abs() < 1.0, "{feet}");

    // Its end by blows.
    strike(&mut app, feet + Vec2::new(0.0, 13.0), 20);
    assert_eq!(satan(&mut app).0.health(), health);
    let sounds = listen(&mut app, 1.5);
    assert!(sounds.contains(&(10, Sfx::SatanDizzy)), "{sounds:?}");
    let (_, feet, cell) = satan(&mut app);
    assert!(
        feet.y < GROUND + 1.0 && cell.1 == 4 && cell.0 < 8,
        "{cell:?}"
    );
    strike(&mut app, feet + Vec2::new(0.0, 13.0), 10);
    assert!((satan(&mut app).0.health() - health + 10.0 / 300.0).abs() < 1e-4);
    // Two jumps are forgotten when he falls: 6 s of peace.
    let sounds = listen(&mut app, 5.4);
    assert_eq!(sounds, []);
    let sounds = listen(&mut app, 1.5);
    assert!(sounds.iter().any(|s| s.1 == Sfx::SatanJump), "{sounds:?}");
}

/// `UseSpecial` of 15 s.
#[test]
fn he_lowers_his_field_himself() {
    let mut app = fight(248.0, Plan::Shielded);
    let sounds = listen(&mut app, 18.0);
    assert!(
        sounds.iter().any(|s| s.1 == Sfx::SatanChantEnd),
        "{sounds:?}"
    );
    assert!(!sounds.iter().any(|s| s.1 == Sfx::SatanDizzy), "{sounds:?}");
    assert_eq!(count::<ForceField>(&mut app), 0);
}

/// `StartStage2Transformation` and `SetSatanStage2`.
fn second_form(x: f32, plan: Plan) -> App {
    let mut app = fight(x, Plan::Jumping);
    let middle = Vec2::new(0.0, 13.0);
    let at = satan(&mut app).1 + middle;
    strike(&mut app, at, 299);
    assert_eq!(satan(&mut app).0.health(), 0.0);
    wait(&mut app, 1.9);
    strike(&mut app, at, 50);
    assert!(!satan(&mut app).0.is_second());
    assert_eq!(satan(&mut app).2, (5, 0));
    satan(&mut app).0.plan = plan;
    wait(&mut app, 0.2);
    app
}

#[test]
fn he_comes_back_in_flames() {
    let mut app = second_form(248.0, Plan::Jumping);
    let (now, feet, _) = satan(&mut app);
    assert!(now.is_second() && now.health() == 1.0);
    assert_eq!(feet, Vec2::new(248.0, GROUND));
    assert_eq!(app.world().resource::<Weather>().sky, Some(Sky::Burning));
    let sounds = listen(&mut app, 2.6);
    assert_eq!(sounds.last().unwrap().1, Sfx::FireSatanGreet, "{sounds:?}");
}

/// `StartFlameFiring` in the air: 1.8 s, and a fan of flames for 0.54 s.
#[test]
fn the_second_form_spits_flames() {
    let mut app = second_form(248.0, Plan::Jumping);
    let flames = |app: &mut App, seconds: f32| {
        let mut seen = std::collections::HashMap::new();
        for _ in 0..(seconds * 60.0) as usize {
            wait(app, 1.0 / 60.0);
            let world = app.world_mut();
            let mut balls = world.query_filtered::<(Entity, &Transform), With<Fireball>>();
            for (ball, tf) in balls.iter(world) {
                let turn = tf.rotation.to_scaled_axis().z.to_degrees();
                seen.entry(ball).or_insert(turn);
            }
        }
        let mut all: Vec<_> = seen.into_iter().collect();
        all.sort_by_key(|(ball, _)| ball.index());
        all.into_iter().map(|(_, turn)| turn).collect::<Vec<_>>()
    };
    let fan = flames(&mut app, 1.6);
    assert_eq!(fan.len(), 8, "{fan:?}");
    // From below to the hero on the left, 60 degrees in a second.
    let turn = |fan: &[f32]| (fan[0] - fan[fan.len() - 1]).rem_euclid(360.0);
    assert!((turn(&fan) - 28.0).abs() < 3.0, "{fan:?}");

    // On the ground: 0.6 s, and half as fast.
    let mut app = second_form(248.0, Plan::Blasting);
    let fan = flames(&mut app, 1.9);
    assert_eq!(fan.len(), 8, "{fan:?}");
    assert!((turn(&fan) - 14.0).abs() < 2.0, "{fan:?}");
}

/// `AnimateSpecial2` and `CallWorm`.
#[test]
fn satan_vanishes_and_calls_four_worms() {
    let mut app = second_form(312.0, Plan::Worms);
    let mut calls = vec![];
    let mut seen = std::collections::HashSet::new();
    let mut cells = vec![];
    for frame in 0..(10 * 60) {
        // Nothing hurts him in the dark.
        if frame % 60 == 59 && frame < 560 {
            strike(&mut app, Vec2::new(312.0, GROUND + 13.0), 16);
        } else {
            wait(&mut app, 1.0 / 60.0);
        }
        assert_eq!(satan(&mut app).0.health(), 1.0, "{frame}");
        cells.push(satan(&mut app).2);
        let world = app.world_mut();
        let mut worms = world.query::<(Entity, &FlameWorm)>();
        for (entity, worm) in worms.iter(world) {
            if seen.insert(entity) {
                calls.push((frame as f32 / 60.0, worm.landing() - 48.0));
            }
        }
    }
    let gone = cells.iter().filter(|&&cell| cell == (15, 10)).count();
    assert!((475..485).contains(&gone), "{gone}");
    // He comes back where he was.
    assert_eq!((cells[580].1, cells[599]), (10, (0, 0)));
    assert_eq!(satan(&mut app).1, Vec2::new(312.0, GROUND));
    let start = calls[0].0;
    let calls: Vec<(i32, i32)> = calls
        .iter()
        .map(|(time, x)| (((time - start) * 10.0).round() as i32, *x as i32))
        .collect();
    // The arcs start in the middles of blocks: -236, 236, -212, and 212 px away,
    // and then 160 px back.
    assert_eq!(calls, [(0, -72), (3, 88), (13, -40), (18, 56)]);
}

fn cue(app: &mut App, kind: i32) {
    app.world_mut().write_message(LevelCue { kind, arg: 2000 });
}

/// `StartDeathRattle` and `primedToSelfDestruct`.
#[test]
fn he_dies_over_his_throne_and_eats_the_world() {
    let mut app = second_form(248.0, Plan::Worms);
    strike(&mut app, Vec2::new(248.0, GROUND + 13.0), 300);
    wait(&mut app, 1.0);
    let view = app.world().resource::<TriggerRuntime>().boss_view;
    let (_, feet, cell) = satan(&mut app);
    assert_eq!(view, Some(feet + Vec2::new(0.0, 24.0)));
    assert!(feet.y == GROUND && cell.1 == 8, "{feet} {cell:?}");
    wait(&mut app, 7.0);
    let (_, feet, cell) = satan(&mut app);
    let throne = Vec2::new(248.0 - 32.0, GROUND + 112.0);
    assert!((feet.x - throne.x).abs() <= 8.0, "{feet}");
    assert!((0.0..24.0).contains(&(feet.y - throne.y)), "{feet}");
    assert_eq!(cell, (23, 9));
    assert_eq!(app.world().resource::<TriggerRuntime>().boss_view, None);
    wait(&mut app, 3.0);
    assert_eq!(count::<ForceField>(&mut app), 0);

    cue(&mut app, 23);
    wait(&mut app, 1.9);
    assert_eq!(count::<ForceField>(&mut app), 0);
    wait(&mut app, 0.2);
    let scale = |app: &mut App| {
        let world = app.world_mut();
        let mut fields = world.query::<&ForceField>();
        fields.single(world).unwrap().scale()
    };
    let start = scale(&mut app);
    wait(&mut app, 1.0);
    let first = scale(&mut app) - start;
    wait(&mut app, 4.5);
    let start = scale(&mut app);
    wait(&mut app, 1.0);
    // 2 s and 2.5 s later: a third more each time.
    let ratio = (scale(&mut app) - start) / first;
    assert!((1.4..2.0).contains(&ratio), "{ratio}");
}

/// `forceFieldTime`, `attackTime`, and the others pass 2.5 times faster.
#[test]
fn he_is_faster_in_the_hard_mode() {
    let start = |is_hard: bool| {
        let mut app = arena(248.0);
        let mut settings = GameSettings::default();
        if is_hard {
            settings.mode = GameMode::Hard;
        }
        app.insert_resource(settings);
        strike(&mut app, Vec2::new(248.0, GROUND + 13.0), 1);
        let sounds = listen(&mut app, 2.0);
        sounds.iter().find(|s| s.1 == Sfx::SatanJump).unwrap().0
    };
    let (normal, hard) = (start(false), start(true));
    assert!((13..=15).contains(&normal), "{normal}");
    assert!((5..=7).contains(&hard), "{hard}");
}

/// `Gib(DamageType.OutOfBounds)`.
#[test]
fn he_does_not_fall_out_of_the_level() {
    let mut app = fight(248.0, Plan::Jumping);
    let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
    for row in &mut grid.cells {
        row[13..18].fill(0);
    }
    wait(&mut app, 12.0);
    let (_, feet, cell) = satan(&mut app);
    assert!(
        feet.y > GROUND + 100.0 && cell == (23, 9),
        "{feet} {cell:?}"
    );
}

/// The red width of the shown bar and the white one.
fn gauge(app: &mut App) -> Option<(f32, f32)> {
    let world = app.world_mut();
    let mut bars = world.query_filtered::<&Visibility, With<HealthBar>>();
    let shown = bars.iter(world).any(|vis| *vis != Visibility::Hidden);
    let mut widths = (0.0, 0.0);
    for (gauge, sprite) in world.query::<(&HealthGauge, &Sprite)>().iter(world) {
        let width = sprite.custom_size.unwrap().x;
        match gauge {
            HealthGauge::Fill => widths.0 = width,
            HealthGauge::Trail => widths.1 = width,
        }
    }
    shown.then_some(widths)
}

/// `HealthBar.SetHealthBarSize`: 252 px, `whiteBarDecayDelay`.
#[test]
fn the_event_shows_the_bar_of_his_health() {
    let at = Vec2::new(200.0, GROUND + 13.0);
    let mut app = arena(200.0);
    wait(&mut app, 0.1);
    assert_eq!(gauge(&mut app), None);
    cue(&mut app, 10);
    wait(&mut app, 0.1);
    assert_eq!(gauge(&mut app), Some((252.0, 252.0)));

    strike(&mut app, at, 100);
    let (red, white) = gauge(&mut app).unwrap();
    assert!((red - 168.0).abs() < 0.1 && white == 252.0, "{red} {white}");
    wait(&mut app, 0.25);
    assert_eq!(gauge(&mut app).unwrap().1, 252.0);
    wait(&mut app, 0.5);
    let white = gauge(&mut app).unwrap().1;
    assert!((195.0..215.0).contains(&white), "{white}");
    wait(&mut app, 2.0);
    let (red, white) = gauge(&mut app).unwrap();
    assert!((white - red).abs() < 0.1, "{red} {white}");
}

#[test]
fn there_is_no_bar_without_satan() {
    let mut app = arena(200.0);
    let world = app.world_mut();
    let satan = world.query_filtered::<Entity, With<Satan>>();
    let satan = { satan }.single(world).unwrap();
    world.despawn(satan);
    cue(&mut app, 10);
    wait(&mut app, 0.1);
    assert_eq!(gauge(&mut app), None);
}

/// `_letterBoxHide`.
#[test]
fn the_bar_gives_way_to_the_black_bars() {
    let mut app = arena(200.0);
    let letterbox = |app: &mut App, amount: f32| {
        app.world_mut().resource_mut::<TriggerRuntime>().letterbox = LetterBox::at(amount);
    };
    letterbox(&mut app, 0.1);
    cue(&mut app, 10);
    wait(&mut app, 0.1);
    assert_eq!(gauge(&mut app), None);
    letterbox(&mut app, 0.0);
    wait(&mut app, 0.1);
    assert_eq!(gauge(&mut app), Some((252.0, 252.0)));
}

/// `SetUnit` of `FinishStage2Transformation`, and
/// `hideBecauseUnitIsDeadDelay`: 3 s for his two deaths together.
#[test]
fn the_bar_fills_again_for_his_second_form() {
    let at = Vec2::new(200.0, GROUND + 13.0);
    let mut app = fight(200.0, Plan::Idle);
    cue(&mut app, 10);
    wait(&mut app, 0.1);
    strike(&mut app, at, 300);
    assert_eq!(gauge(&mut app).unwrap().0, 0.0);
    satan(&mut app).0.plan = Plan::Jumping;
    while !satan(&mut app).0.is_second() {
        wait(&mut app, 1.0 / 60.0);
    }
    wait(&mut app, 0.2);
    let (red, _) = gauge(&mut app).unwrap();
    assert!((120.0..180.0).contains(&red), "{red}");
    wait(&mut app, 1.8);
    assert!(gauge(&mut app).unwrap().0 > 251.0);

    let at = satan(&mut app).1 + Vec2::new(0.0, 13.0);
    strike(&mut app, at, 300);
    wait(&mut app, 0.5);
    assert_eq!(satan(&mut app).0.health(), 0.0);
    assert!(gauge(&mut app).is_some());
    wait(&mut app, 1.0);
    assert_eq!(gauge(&mut app), None);
}
