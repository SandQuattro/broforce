//! Melee and specials while hanging on a wall.

use super::bros::{give_special_ammo, press_melee, press_special};
use super::*;

const WALL_COL: usize = 6;

fn slide() -> PlayerInput {
    hold(false, false, false, true)
}

fn climb() -> PlayerInput {
    hold(true, false, false, true)
}

/// `button` pressed for this frame while the directions stay held.
fn with(button: PlayerInput, held: PlayerInput) -> PlayerInput {
    PlayerInput {
        melee_just_pressed: button.melee_just_pressed,
        special_just_pressed: button.special_just_pressed,
        ..held
    }
}

fn hero(app: &mut App) -> (Player, Vec2) {
    let feet = player_state(app).0;
    let world = app.world_mut();
    let player = world.query::<&Player>().single(world).unwrap();
    (player.clone(), feet)
}

/// Bros with `canWallClimb`.
fn climbers() -> impl Iterator<Item = &'static bro_defs::BroDef> {
    bro_defs::BROS.iter().filter(|def| def.can_wall_climb)
}

/// Bro `id` sliding down the left side of a thick, sturdy wall.
fn wall_app(id: usize) -> App {
    let mut app = bro_app(id);
    // Anderbro's air dash is armed on the ground.
    run_for(&mut app, 0.1, PlayerInput::default());
    give_special_ammo(&mut app);
    for row in 1..=8 {
        let cols = WALL_COL..=WALL_COL + 6;
        app.world_mut().resource_mut::<TerrainGrid>().cells[row][cols.clone()].fill(2);
        app.world_mut().resource_mut::<TerrainHealth>().hp[row][cols].fill(100);
    }
    let feet = Vec2::new(
        WALL_COL as f32 * TILE - TILE * 0.5 - TERRAIN_HALF.x,
        5.0 * TILE,
    );
    let world = app.world_mut();
    world
        .query_filtered::<&mut Transform, With<Player>>()
        .single_mut(world)
        .unwrap()
        .translation = (feet + Vec2::Y * SPRITE_OFFSET_Y).extend(Z_PLAYER);
    run_for(&mut app, 0.1, slide());
    assert_eq!(hero(&mut app).0.wall_dir, 1, "bro {id} must hang on");
    app
}

/// Body cell, gun cell, entity count, and wall health per frame after pressing
/// `button`.
fn wall_trace(id: usize, button: PlayerInput) -> Vec<(Option<Rect>, Option<Rect>, usize, i32)> {
    let mut app = wall_app(id);
    (0..30)
        .map(|frame| {
            let input = if frame == 0 {
                with(button, slide())
            } else {
                slide()
            };
            step_app(&mut app, input);
            let world = app.world_mut();
            let mut body = world.query_filtered::<&Sprite, With<Player>>();
            let mut gun = world.query_filtered::<&Sprite, With<GunVisual>>();
            (
                body.single(world).unwrap().rect,
                gun.single(world).unwrap().rect,
                world.query::<Entity>().iter(world).count(),
                world.resource::<TerrainHealth>().hp.iter().flatten().sum(),
            )
        })
        .collect()
}

#[test]
fn every_bro_can_melee_and_use_his_special_on_a_wall() {
    // `PressSpecial`, `PressHighFiveMelee`, and `StartMelee` never look at `WallDrag`.
    for (name, button) in [("melee", press_melee()), ("special", press_special())] {
        let ignored: Vec<_> = climbers()
            .map(|def| def.id)
            .filter(|&id| wall_trace(id, PlayerInput::default()) == wall_trace(id, button))
            .collect();
        assert!(ignored.is_empty(), "no wall {name}: {ignored:?}");
    }
}

#[test]
fn xebro_has_no_melee_on_a_wall() {
    // The `Xebro.WallDrag` setter cancels it.
    let mut app = wall_app(35);
    step_app(&mut app, with(press_melee(), slide()));
    assert!(!buffs(&app).punch.active && !buffs(&app).xebro.flip_melee);
}

#[test]
fn melee_with_up_dashes_along_the_wall() {
    // `Nebro.PressHighFiveMelee` and `BroLee.PressHighFiveMelee`; a wall only
    // stops the dash that runs into it.
    for id in [14, 34] {
        let mut app = wall_app(id);
        // Hanging on the wall gives a used dash back (`SetAirdashAvailable`).
        let mut spent = app.world_mut().resource_mut::<ActiveSpecialBuffs>();
        spent.anderbro_airdash_available = false;
        spent.bro_lee.airdash.used = [true; 4];
        step_app(&mut app, slide());
        let start = hero(&mut app).1.y;
        step_app(&mut app, with(press_melee(), climb()));
        run_for(&mut app, 0.1, climb());
        let rise = hero(&mut app).1.y - start;
        assert!(rise > 20.0, "bro {id} rose only {rise} px");
    }
}

#[test]
fn melee_keeps_the_hero_on_the_wall() {
    for def in climbers() {
        // Air dashes, the teleport, and the jetpack recoil move the hero on their own.
        if [14, 27, 29, 34].contains(&def.id) {
            continue;
        }
        let mut app = wall_app(def.id);
        let start = hero(&mut app).1;
        for frame in 1..=20 {
            let button = if frame == 1 {
                press_melee()
            } else {
                PlayerInput::default()
            };
            step_app(&mut app, with(button, slide()));
            let (player, feet) = hero(&mut app);
            assert_eq!(player.wall_dir, 1, "{} let go in {frame}", def.name);
            // `ClampWallDragYI`: never faster than 40 px/s.
            let slid = start.y - feet.y;
            let limit = 40.0 / 60.0 * frame as f32;
            assert!(
                (0.0..=limit + 0.01).contains(&slid),
                "{} slid {slid} px in {frame} frames",
                def.name
            );
        }
    }
}

#[test]
fn an_attack_pauses_the_knife_climb() {
    // `AnimateWallClimb` does not run meanwhile, and `up` keeps `wallDragTime`
    // positive, so `ClampWallDragYI` holds the hero in place.
    for (name, button) in [("melee", press_melee()), ("special", press_special())] {
        let mut app = wall_app(0);
        run_for(&mut app, 0.6, climb());
        // The knife has just been pulled out: nothing carries the hero upward.
        while hero(&mut app).0.vel.y > 0.0 {
            step_app(&mut app, climb());
        }
        let start = hero(&mut app).1.y;
        step_app(&mut app, with(button, climb()));
        let busy = |app: &mut App| {
            let special = hero(app).0.using_special;
            special || buffs(app).rambro_knife_active
        };
        assert!(busy(&mut app), "{name} must start");
        let mut frames = 0;
        while busy(&mut app) {
            assert_eq!(hero(&mut app).1.y, start, "{name} must hold him still");
            step_app(&mut app, climb());
            frames += 1;
        }
        assert!(frames > 5, "{name} took {frames} frames");
        run_for(&mut app, 0.6, climb());
        assert!(hero(&mut app).1.y > start + 8.0, "climbs on after {name}");
    }
}

#[test]
fn a_melee_that_has_hit_ends_against_the_wall() {
    // `BroBase.HitLeftWall` / `HitRightWall`.
    type Running = fn(&ActiveSpecialBuffs) -> bool;
    let melees: [(usize, Running); 20] = [
        (0, |b| b.rambro_knife_active),
        (2, |b| b.broracus_melee_active),
        (3, |b| b.brodell_kick_active),
        (4, |b| b.brohard_whip_active),
        (5, |b| b.punch.active),
        (7, |b| b.dredd_tazer_active),
        (9, |b| b.snake_bat_active),
        (10, |b| b.brominator_melee_active),
        (11, |b| b.brobocop_melee_active),
        (13, |b| b.ash_melee_active),
        (16, |b| b.brochete_melee_active),
        (19, |b| b.van_damme_kick.active),
        (21, |b| b.brodell_kick_active),
        (22, |b| b.cherry.kick_frame.is_some()),
        (23, |b| b.punch.active),
        (30, |b| b.broden.uppercut_frame.is_some()),
        (31, |b| b.punch.active),
        (33, |b| b.tank_bro.smash.active),
        (39, |b| b.broffy.melee_frame.is_some()),
        (40, |b| b.desperabro.melee_active),
    ];
    for (id, running) in melees {
        let struck = |app: &App| {
            // Brominator's falling slam does not reach the wall itself.
            let slammed = buffs(app).brominator_melee_hit;
            let hp = &app.world().resource::<TerrainHealth>().hp;
            slammed || hp.iter().flatten().any(|hp| (1..100).contains(hp))
        };
        let mut app = wall_app(id);
        app.world_mut()
            .resource_mut::<TerrainHealth>()
            .hp
            .iter_mut()
            .flatten()
            .for_each(|hp| *hp = 100);
        step_app(&mut app, with(press_melee(), slide()));
        assert!(running(buffs(&app)), "bro {id} must start his melee");
        let mut frames = 0;
        while !struck(&app) {
            step_app(&mut app, slide());
            frames += 1;
            assert!(frames < 60, "bro {id} never hit the wall");
        }
        step_app(&mut app, slide());
        assert!(!running(buffs(&app)), "bro {id} goes on after the hit");
    }
}

#[test]
fn indiana_cannot_swing_while_he_climbs() {
    let swinging = |app: &mut App| {
        let world = app.world_mut();
        world.query::<&PlayerMelee>().single(world).unwrap().timer > 0.0
    };
    // `StartKnifeMelee` checks `wallClimbing`.
    let mut app = wall_app(12);
    run_for(&mut app, 0.1, climb());
    step_app(&mut app, with(press_melee(), climb()));
    assert!(!swinging(&mut app));

    // `SetGunSprite` drops the swing as soon as he starts to climb.
    let mut app = wall_app(12);
    step_app(&mut app, with(press_melee(), slide()));
    assert!(swinging(&mut app));
    step_app(&mut app, slide());
    step_app(&mut app, climb());
    assert!(!swinging(&mut app));
}

#[test]
fn the_climb_never_slips_back() {
    // `ClampWallDragYI` keeps `yI >= 0` while up is held.
    for def in climbers() {
        let mut app = wall_app(def.id);
        let mut top = hero(&mut app).1.y;
        for frame in 1..=40 {
            step_app(&mut app, climb());
            let y = hero(&mut app).1.y;
            assert!(y >= top, "{} slipped {} px in {frame}", def.name, top - y);
            top = y;
        }
    }
}

#[test]
fn the_brode_keeps_his_grip_during_the_palm() {
    // `TheBrode.PressSpecial` does not take the directions away.
    let mut app = wall_app(24);
    step_app(&mut app, with(press_special(), slide()));
    while hero(&mut app).0.using_special {
        assert_eq!(hero(&mut app).0.wall_dir, 1);
        step_app(&mut app, slide());
    }
}

#[test]
fn every_special_ends() {
    // `AnimateWallClimb` waits for `usingSpecial`: a flag that stays set would
    // end climbing, melee, and firing for good.
    for def in bro_defs::BROS.iter() {
        let mut app = bro_app(def.id);
        run_for(&mut app, 0.1, PlayerInput::default());
        give_special_ammo(&mut app);
        step_app(&mut app, press_special());
        run_for(&mut app, 2.0, PlayerInput::default());
        assert!(!hero(&mut app).0.using_special, "{} is stuck", def.name);
    }
}
