//! Attacks and grip while hanging on a wall.

use super::bros::{give_special_ammo, press_melee, press_special};
use super::*;
use crate::player::bros::bronan::SlamPhase;

pub(super) const WALL_COL: usize = 6;

pub(super) fn slide() -> PlayerInput {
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

pub(super) fn hero(app: &mut App) -> (Player, Vec2) {
    let feet = player_state(app).0;
    let world = app.world_mut();
    let player = world.query::<&Player>().single(world).unwrap();
    (player.clone(), feet)
}

/// Fire held together with the directions.
fn shoot(held: PlayerInput) -> PlayerInput {
    PlayerInput {
        fire_held: true,
        ..held
    }
}

/// Bros with `canWallClimb`.
pub(super) fn climbers() -> impl Iterator<Item = &'static bro_defs::BroDef> {
    bro_defs::BROS.iter().filter(|def| def.can_wall_climb)
}

/// Bro `id` sliding down the left side of a thick, sturdy wall.
pub(super) fn wall_app(id: usize) -> App {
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
fn a_wall_gives_used_air_dashes_back() {
    // `ConstrainToWalls` calls `SetAirdashAvailable`.
    let mut app = wall_app(14);
    app.world_mut()
        .resource_mut::<ActiveSpecialBuffs>()
        .anderbro_airdash_used
        .up = true;
    step_app(&mut app, slide());
    assert_eq!(buffs(&app).anderbro_airdash_used, default());
}

#[test]
fn melee_with_up_dashes_along_the_wall() {
    // `BroLee.PressHighFiveMelee`; a wall only stops the dash that runs into it.
    let mut app = wall_app(34);
    // Hanging on the wall gives a used dash back (`SetAirdashAvailable`).
    app.world_mut()
        .resource_mut::<ActiveSpecialBuffs>()
        .bro_lee
        .airdash
        .used = [true; 4];
    step_app(&mut app, slide());
    let start = hero(&mut app).1.y;
    // `Airdash`: the direction to the wall would win over Up.
    let up = PlayerInput {
        move_y: 1.0,
        ..default()
    };
    step_app(&mut app, with(press_melee(), up));
    run_for(&mut app, 0.1, up);
    let rise = hero(&mut app).1.y - start;
    assert!(rise > 20.0, "he rose only {rise} px");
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

#[test]
fn every_bro_can_fire_on_a_wall() {
    // `RunFiring` never looks at `WallDrag`. Some bros fire on release, and
    // Indiana (12) whips himself off the wall.
    let ignored: Vec<_> = climbers()
        .map(|def| def.id)
        .filter(|&id| id != 12)
        .filter(|&id| {
            let mut app = wall_app(id);
            let mut idle = wall_app(id);
            let wall = |app: &mut App| {
                let world = app.world_mut();
                let entities = world.query::<Entity>().iter(world).count();
                let hp: i32 = world.resource::<TerrainHealth>().hp.iter().flatten().sum();
                (entities, hp)
            };
            (0..90).all(|frame| {
                let mut input = shoot(slide());
                input.fire_just_pressed = frame == 0;
                step_app(&mut app, if frame < 60 { input } else { slide() });
                step_app(&mut idle, slide());
                wall(&mut app) == wall(&mut idle)
            })
        })
        .collect();
    assert!(ignored.is_empty(), "no wall fire: {ignored:?}");
}

#[test]
fn bronan_climbs_except_during_his_slam() {
    // His prefab has no `canWallClimb`; `CalculateMovement` sets it to
    // `!usingSpecial` in every frame.
    let mut app = wall_app(17);
    let start = hero(&mut app).1.y;
    run_for(&mut app, 1.0, climb());
    assert!(hero(&mut app).1.y > start + 8.0);

    step_app(&mut app, with(press_special(), climb()));
    run_for(&mut app, 0.1, climb());
    assert_ne!(buffs(&app).bronan.slam, SlamPhase::Idle);
    assert_eq!(hero(&mut app).0.wall_dir, 0);
}

#[test]
fn bronan_strikes_at_once_on_a_wall() {
    // `BronanTheBrobarian.StartFiring`; `RunGun` waits until he lets go.
    let wall = |app: &App| -> i32 {
        let hp = &app.world().resource::<TerrainHealth>().hp;
        hp.iter().flatten().sum()
    };
    let mut app = wall_app(17);
    for press in 0..2 {
        let before = wall(&app);
        let mut input = shoot(slide());
        input.fire_just_pressed = true;
        step_app(&mut app, input);
        assert!(wall(&app) < before, "press {press}");
        let after = wall(&app);
        run_for(&mut app, 0.1, shoot(slide()));
        step_app(&mut app, slide());
        assert_eq!(wall(&app), after, "one strike per press");
        assert_eq!(buffs(&app).bronan.gun_frame, 4);
    }
}

/// Bro 0 on the ground right beside the wall.
fn grounded_beside_the_wall() -> App {
    let mut app = wall_app(0);
    while !hero(&mut app).0.grounded {
        step_app(&mut app, slide());
    }
    app
}

/// Holds `input` for `frames` and returns the height gained in every frame.
fn rises(app: &mut App, input: PlayerInput, frames: usize) -> Vec<f32> {
    let mut y = hero(app).1.y;
    let mut gained = Vec::new();
    for _ in 0..frames {
        step_app(app, input);
        let now = hero(app).1.y;
        gained.push(now - y);
        y = now;
    }
    gained
}

#[test]
fn a_fresh_grip_holds_for_a_moment() {
    // `ConstrainToWalls`: `wallDragTime = 0.2`; `ClampWallDragYI`.
    let mut app = wall_app(0);
    run_for(&mut app, 0.2, PlayerInput::default());
    let falling = hero(&mut app).0;
    assert!(falling.wall_dir == 0 && falling.vel.y < -100.0);

    let rise = rises(&mut app, slide(), 30);
    assert_eq!(rise[..11], [0.0; 11], "the grip must stop the fall");
    assert!(rise[13] < 0.0, "and let go after 0.2 s");
    assert!((rise[29] + 40.0 / 60.0).abs() < 0.01, "sliding at 40 px/s");
}

#[test]
fn up_renews_the_grip() {
    let mut app = wall_app(0);
    run_for(&mut app, 0.5, slide());
    step_app(&mut app, climb());
    let rise = rises(&mut app, slide(), 20);
    assert!(rise[..11].iter().all(|&dy| dy >= 0.0), "{rise:?}");
    assert!(rise[14] < 0.0, "{rise:?}");
}

#[test]
fn a_fast_jump_does_not_catch_the_wall() {
    // `yI <= maxWallClimbYI`.
    let mut app = grounded_beside_the_wall();
    let mut input = PlayerInput {
        jump_just_pressed: true,
        jump_button_just_pressed: true,
        jump_held: true,
        ..slide()
    };
    let mut reached = 0;
    for _ in 0..60 {
        step_app(&mut app, input);
        input.jump_just_pressed = false;
        input.jump_button_just_pressed = false;
        let player = hero(&mut app).0;
        if player.wall_dir != 0 {
            assert!(player.vel.y <= 100.0);
            assert!(reached > 3, "the knife must be ready before the wall");
            // Jump is still held, so he climbs on at once.
            assert_eq!(player.action, Action::WallClimb);
            return;
        }
        // `AnimateWallAnticipation` waits for the end of `jumpTime`.
        let world = app.world_mut();
        let body = world
            .query_filtered::<&Sprite, With<Player>>()
            .single(world)
            .unwrap()
            .rect;
        let gun = *world
            .query_filtered::<&Visibility, With<GunVisual>>()
            .single(world)
            .unwrap();
        let knife = [frame_rect(12, 2), frame_rect(13, 2)]
            .iter()
            .any(|&cell| body == Some(cell));
        assert_eq!(knife, player.jump_hold <= 0.0, "body {body:?}");
        assert_eq!(gun == Visibility::Hidden, knife);
        reached += usize::from(knife);
    }
    panic!("he never caught the wall");
}

#[test]
fn a_shooting_hero_does_not_reach_for_the_wall() {
    let mut app = grounded_beside_the_wall();
    let mut input = shoot(slide());
    input.jump_just_pressed = true;
    input.jump_button_just_pressed = true;
    input.jump_held = true;
    step_app(&mut app, input);
    input.jump_just_pressed = false;
    input.jump_button_just_pressed = false;
    while hero(&mut app).0.vel.y > 120.0 {
        assert_eq!(hero(&mut app).0.action, Action::Air);
        step_app(&mut app, input);
    }
}

#[test]
fn no_grip_right_above_the_ground() {
    // `Y - groundHeight > 6`.
    for (height, grip) in [(5.0, 0), (9.0, 1)] {
        let mut app = wall_app(0);
        let world = app.world_mut();
        world
            .query_filtered::<&mut Transform, With<Player>>()
            .single_mut(world)
            .unwrap()
            .translation
            .y = TILE * 0.5 + height + SPRITE_OFFSET_Y;
        step_app(&mut app, slide());
        assert_eq!(hero(&mut app).0.wall_dir, grip, "{height} px");
    }
}

#[test]
fn firing_holds_the_hero_on_the_wall() {
    // `RunMovement`: `if (WallDrag && fire) wallDragTime = 0.25`.
    let mut app = wall_app(0);
    run_for(&mut app, 0.5, slide());
    run_for(&mut app, 2.0 / 60.0, shoot(slide()));
    assert_eq!(rises(&mut app, shoot(slide()), 60), [0.0; 60]);
    let rise = rises(&mut app, slide(), 20);
    assert_eq!(rise[..14], [0.0; 14]);
    assert!(rise[17] < 0.0, "{rise:?}");
}

#[test]
fn fire_puts_the_knife_climb_on_hold() {
    // `ChangeFrame`: `wallClimbing && !fire`; `ApplyWallClimbingGravity` still
    // lifts him at 30 px/s from frame 8 on.
    let mut app = wall_app(0);
    let rise = rises(&mut app, shoot(climb()), 40);
    assert_eq!(rise[..10], [0.0; 10]);
    for dy in &rise[25..] {
        assert!((dy - 0.5).abs() < 0.01, "{rise:?}");
    }
    assert_eq!(hero(&mut app).0.action, Action::WallDrag);

    let rise = rises(&mut app, climb(), 40);
    assert!(rise.iter().any(|&dy| dy > 2.0), "the stabs must go on");
}

#[test]
fn letting_go_of_up_keeps_the_knife_in_the_wall() {
    // Only a fresh grip resets `frame`.
    let mut app = wall_app(0);
    while hero(&mut app).0.frame != 4 || hero(&mut app).0.action != Action::WallClimb {
        step_app(&mut app, climb());
    }
    step_app(&mut app, slide());
    let player = hero(&mut app).0;
    assert_eq!(player.action, Action::WallDrag);
    assert!(player.frame >= 4, "frame {}", player.frame);
}

#[test]
fn the_gun_recoil_waits_on_the_wall() {
    // `RunGun` returns while `WallDrag`.
    let running: Vec<_> = climbers()
        .map(|def| def.id)
        .filter(|&id| {
            let mut app = wall_app(id);
            let mut input = shoot(slide());
            input.fire_just_pressed = true;
            step_app(&mut app, input);
            let mut frames = 0;
            while hero(&mut app).0.gun_frame == 0 && frames < 60 {
                step_app(&mut app, shoot(slide()));
                frames += 1;
            }
            step_app(&mut app, slide());
            let recoil = hero(&mut app).0.gun_frame;
            run_for(&mut app, 0.5, slide());
            let player = hero(&mut app).0;
            player.wall_dir != 0 && recoil != 0 && player.gun_frame != recoil
        })
        .collect();
    // `Brochete.RunGun` and `LeeBroxmas.RunGun` have no such check, and Bro in
    // Black's shot throws him off the wall for a moment.
    assert_eq!(running, [8, 16, 42]);
}

#[test]
fn fire_ends_a_melee_on_the_wall() {
    // `UseFire` calls `CancelMelee`.
    type Running = fn(&ActiveSpecialBuffs) -> bool;
    let melees: [(usize, Running); 8] = [
        (0, |b| b.rambro_knife_active),
        (3, |b| b.brodell_kick_active),
        (4, |b| b.brohard_whip_active),
        (9, |b| b.snake_bat_active),
        (16, |b| b.brochete_melee_active),
        (25, |b| b.punch.active),
        (39, |b| b.broffy.melee_frame.is_some()),
        (40, |b| b.desperabro.melee_active),
    ];
    for (id, running) in melees {
        let mut app = wall_app(id);
        step_app(&mut app, with(press_melee(), slide()));
        assert!(running(buffs(&app)), "bro {id} must start his melee");
        step_app(&mut app, shoot(slide()));
        assert!(!running(buffs(&app)), "bro {id}");
    }
}

#[test]
fn the_whip_throws_indiana_off_the_wall() {
    // `IndianaBrones.StartFiring`: `xIBlast -= 190`, `yI += 70`.
    let mut app = wall_app(12);
    let start = hero(&mut app).1;
    let mut input = shoot(slide());
    input.fire_just_pressed = true;
    step_app(&mut app, input);
    assert!(buffs(&app).whip_phase != WhipPhase::Inactive);
    let away: Vec<f32> = (0..40)
        .map(|_| {
            step_app(&mut app, slide());
            start.x - hero(&mut app).1.x
        })
        .collect();
    let farthest = away.iter().copied().fold(0.0, f32::max);
    assert!((8.0..20.0).contains(&farthest), "{away:?}");
    assert!(away[39].abs() < 0.1, "he must come back: {away:?}");
}

#[test]
fn indiana_cracks_the_whip_once_per_press() {
    // `IndianaBrones.RunFiring`: `fire && !wasFire`.
    let mut app = bro_app(12);
    run_for(&mut app, 0.1, PlayerInput::default());
    let mut cracks = 0;
    let mut winding = false;
    for _ in 0..90 {
        step_app(&mut app, shoot(PlayerInput::default()));
        let now = buffs(&app).whip_phase == WhipPhase::Windup;
        cracks += usize::from(now && !winding);
        winding = now;
    }
    assert_eq!(cracks, 1);
}
