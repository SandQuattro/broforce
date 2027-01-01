use bevy::prelude::*;

use crate::doodads::DoodadSprites;
use crate::extraction::ExtractionState;
use crate::parallax::ParallaxCamera;
use crate::player::{Explosion, Player, PlayerLife, SPRITE_OFFSET_Y};
use crate::terrain::TerrainGrid;
use crate::vehicles::trucks::MookTruck;
use crate::vehicles::wreck_at;

use super::*;

use crate::extraction::update_extraction;
use std::time::Duration;

fn flat_grid() -> TerrainGrid {
    let mut cells = vec![vec![0u8; 32]; 16];
    cells[1].fill(1);
    TerrainGrid {
        width: 32,
        height: 16,
        cells,
        back: vec![vec![0u8; 32]; 16],
        ..default()
    }
}

#[test]
fn mook_truck_explodes_on_death() {
    let mut app = App::new();
    app.add_message::<Explosion>();
    app.add_message::<EnemyExplosion>();
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();
    app.insert_resource(Time::<()>::default());
    app.insert_resource(flat_grid());
    app.insert_resource(DoodadSprites::default());
    let truck_e = app
        .world_mut()
        .spawn((
            Sprite::default(),
            Transform::from_xyz(200.0, 56.0, Z_VEHICLE),
            MookTruck::default(),
        ))
        .id();
    app.world_mut().spawn((
        Player {
            spawn: Vec2::new(140.0, 24.0),
            vel: Vec2::ZERO,
            facing: 1.0,
            grounded: true,
            ducking: false,
            on_ladder: false,
            wall_dir: 0,
            action: crate::player::Action::Idle,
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
            special_ammo: 3,
            using_special: false,
            special_thrown: false,
        },
        PlayerLife {
            dead: false,
            timer: 0.0,
            invuln: 0.0,
            hit_applied: false,
        },
        Transform::from_xyz(140.0, 24.0 + SPRITE_OFFSET_Y, 0.0),
    ));
    app.add_systems(
        Update,
        (
            |mut t: ResMut<Time>| t.advance_by(Duration::from_secs_f64(1.0 / 60.0)),
            update_vehicles_and_bosses,
            crate::vehicles::trucks::drive_trucks,
        )
            .chain(),
    );

    // Destroy truck -> bounces and emits fiery Explosion. It takes the
    // whole damage of two barrels.
    for left in [7, -6] {
        app.world_mut().write_message(Explosion {
            pos: Vec2::new(200.0, 56.0),
            radius: 20.0,
            damage: 13,
            ..default()
        });
        app.update();
        let truck = app.world().get::<MookTruck>(truck_e).unwrap();
        assert_eq!(truck.hp, left);
    }
    let tr = app.world().get::<MookTruck>(truck_e).unwrap();
    assert!(tr.dead, "truck entered dead wreck state");
    assert!(tr.chassis.vel.y > 150.0, "destroyed truck bounced upward");
}

#[test]
fn terrorcopter_boss_fires_carpet_bombs_and_triggers_victory_after_15_blasts() {
    let mut app = App::new();
    app.add_message::<Explosion>();
    app.add_message::<EnemyExplosion>();
    app.add_message::<WreckBlast>();
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();
    app.insert_resource(Time::<()>::default());
    app.insert_resource(flat_grid());
    app.insert_resource(DoodadSprites::default());
    app.insert_resource(ExtractionState::default());
    app.world_mut()
        .spawn((ParallaxCamera, Transform::default()));
    app.world_mut().spawn((
        Sprite::default(),
        Visibility::Inherited,
        TerrorcopterMainRotor,
    ));
    app.world_mut().spawn((
        Transform::default(),
        Visibility::Inherited,
        TerrorcopterTailRotor,
    ));
    let boss_e = app
        .world_mut()
        .spawn((
            Sprite::default(),
            Transform::from_xyz(240.0, 120.0, Z_BOSS),
            Terrorcopter {
                hp: 100,
                max_hp: 100,
                dead: false,
                crashed: false,
                alerted: true,
                vel: Vec2::ZERO,
                target: Vec2::new(240.0, 120.0),
                home: Vec2::new(240.0, 120.0),
                facing: -1.0,
                phase: KopterPhase::MovingLeft,
                phase_timer: 2.0,
                fire_timer: 0.2,
                burst_left: 0,
                bomb_timer: 0.05,
                rotor_time: 0.0,
                smoke_timer: 0.0,
                death_blasts_left: 15,
                death_blast_timer: 0.0,
                hp_bar_spawned: true,
                damage_cooldown: 0.0,
                coop_scaled: false,
            },
        ))
        .id();
    app.world_mut().spawn((
        Player {
            spawn: Vec2::new(160.0, 24.0),
            vel: Vec2::ZERO,
            facing: 1.0,
            grounded: true,
            ducking: false,
            on_ladder: false,
            wall_dir: 0,
            action: crate::player::Action::Idle,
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
            special_ammo: 3,
            using_special: false,
            special_thrown: false,
        },
        PlayerLife {
            dead: false,
            timer: 0.0,
            invuln: 0.0,
            hit_applied: false,
        },
        Transform::from_xyz(160.0, 24.0 + SPRITE_OFFSET_Y, 0.0),
    ));
    app.add_systems(
        Update,
        (
            |mut t: ResMut<Time>| t.advance_by(Duration::from_secs_f64(1.0 / 60.0)),
            update_vehicles_and_bosses,
            update_extraction,
        )
            .chain(),
    );
    app.init_resource::<crate::flow::MissionFail>();

    // MovingLeft pass drops an EnemyBomb!
    for _ in 0..8 {
        app.update();
    }
    let bombs = app
        .world_mut()
        .query::<&EnemyBomb>()
        .iter(app.world())
        .count();
    assert!(bombs >= 1, "Terrorcopter dropped carpet bomb");

    // `MinibossEndCheck`: 15 blasts, and the level is over.
    app.world_mut().get_mut::<Terrorcopter>(boss_e).unwrap().hp = 0;
    let at = app.world().get::<Transform>(boss_e).unwrap().translation;
    // `Tank.MakeEffectsDeath`.
    let wreck = wreck_at(at.truncate() - Vec2::Y * 20.0).giving_grace();
    let mut wrecks = vec![];
    let mut death_booms = 0usize;
    for _ in 0..240 {
        app.update();
        let world = app.world_mut();
        wrecks.extend(world.resource_mut::<Messages<WreckBlast>>().drain());
        death_booms += app
            .world_mut()
            .resource_mut::<Messages<Explosion>>()
            .drain()
            .count();
    }
    assert_eq!(wrecks, [wreck]);
    let world = app.world_mut();
    let mut blazes = world.query_filtered::<&Transform, With<crate::doodads::Blaze>>();
    let blazes: Vec<_> = blazes.iter(world).map(|tf| tf.translation).collect();
    assert_eq!(blazes, [wreck.pos.extend(0.0)]);
    assert!(
        death_booms >= 15,
        "Terrorcopter fired 15 death explosions: {death_booms}"
    );
    assert!(app.world().resource::<ExtractionState>().is_over());
}
