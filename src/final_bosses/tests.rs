use std::time::Duration;

use bevy::prelude::*;

use crate::extraction::{ExtractionState, update_extraction};
use crate::player::{Action, Explosion, Player, PlayerIntro, PlayerLife, SPRITE_OFFSET_Y};
use crate::terrain::TerrainGrid;

use super::{FinalBoss, FinalBossKind, FinalBossSprites, Z_FINAL_BOSS, update_final_bosses};

fn flat_grid() -> TerrainGrid {
    let mut grid = TerrainGrid {
        width: 30,
        height: 20,
        cells: vec![vec![0; 30]; 20],
        back: vec![vec![0; 30]; 20],
        ..Default::default()
    };
    grid.cells[2].fill(1);
    grid
}

fn test_player(feet: Vec2) -> (Transform, PlayerIntro, PlayerLife, Player) {
    (
        Transform::from_xyz(feet.x, feet.y + SPRITE_OFFSET_Y, 0.0),
        PlayerIntro { pending: false },
        PlayerLife::default(),
        Player {
            spawn: feet,
            vel: Vec2::ZERO,
            facing: 1.0,
            grounded: true,
            ducking: false,
            on_ladder: false,
            wall_dir: 0,
            action: Action::Idle,
            frame: 0,
            frame_counter: 0.0,
            frame_rate: 0.0667,
            coyote: 0.0,
            jump_buffer: 0.0,
            jump_hold: 0.0,
            fire_counter: 0.0,
            was_fire: false,
            gun_frame: 0,
            gun_counter: 0.0,
            knife_hand: 0,
            last_knife_stab_y: 0.0,
            special_ammo: 6,
            using_special: false,
            special_thrown: false,
        },
    )
}

#[test]
fn mega_satan_and_goliath_mech_attack_and_die_cleanly() {
    for (kind, end) in [
        (FinalBossKind::MegaSatan, 5.0),
        (FinalBossKind::AlienQueen, 4.0),
        (FinalBossKind::GoliathMech, 0.0),
        (FinalBossKind::MammothKopter, 5.0),
    ] {
        let mut app = App::new();
        app.add_message::<Explosion>();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(flat_grid());
        app.insert_resource(FinalBossSprites::default());
        app.insert_resource(ExtractionState::default());
        app.add_systems(
            Update,
            (
                |mut t: ResMut<Time>| t.advance_by(Duration::from_secs_f64(1.0 / 60.0)),
                update_final_bosses,
                update_extraction,
            )
                .chain(),
        );
        app.init_resource::<crate::flow::MissionFail>();
        let boss = app
            .world_mut()
            .spawn((
                Sprite::default(),
                Transform::from_xyz(220.0, 90.0, Z_FINAL_BOSS),
                FinalBoss {
                    kind,
                    hp: 20,
                    max_hp: 300,
                    phase2: false,
                    dead: false,
                    alerted: true,
                    home: Vec2::new(220.0, 90.0),
                    vel: Vec2::ZERO,
                    facing: -1.0,
                    attack_timer: 0.05,
                    attack_cycle: 0,
                    anim_timer: 0.0,
                    hp_bar_spawned: false,
                    death_blasts: 1,
                    death_timer: 0.0,
                    damage_cooldown: 0.0,
                    damaged_this_frame: false,
                },
            ))
            .id();
        app.world_mut().spawn(test_player(Vec2::new(110.0, 40.0)));
        for _ in 0..8 {
            app.update();
        }
        assert!(app.world().entity(boss).get::<FinalBoss>().unwrap().phase2);
        let bpos = app
            .world()
            .entity(boss)
            .get::<Transform>()
            .unwrap()
            .translation
            .truncate();
        app.world_mut()
            .resource_mut::<Messages<Explosion>>()
            .write(Explosion {
                pos: bpos,
                radius: 80.0,
                damage: 100,
                ..default()
            });
        for _ in 0..25 {
            app.update();
        }
        assert!(
            app.world().get_entity(boss).is_err(),
            "{kind:?} should despawn cleanly on defeat"
        );
        // 25 frames have passed.
        let mut seconds = 25.0 / 60.0;
        while !app.world().resource::<ExtractionState>().is_over() && seconds < 9.0 {
            app.update();
            seconds += 1.0 / 60.0;
        }
        let end: f32 = end;
        assert!(
            (seconds - end.max(25.0 / 60.0)).abs() < 0.1,
            "{kind:?} {seconds}"
        );
    }
}

#[test]
fn boss_death_triggers_slow_snap_back_camera_zoom() {
    let mut triggers = crate::triggers::TriggerRuntime::default();
    triggers.view.ease_to(0.66, 2.5);
    for _ in 0..160 {
        triggers.view.advance(1.0 / 60.0);
    }
    assert!(
        (triggers.view.size - 0.66).abs() < 0.02,
        "ForceSlowSnapBackZoom must converge to target zoom 0.66, got {}",
        triggers.view.size
    );
}
