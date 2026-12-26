//! `Rocket.HitUnits` and `Rocket.Death`: an explosive shot explodes on
//! everything that stops it, and not only on a mook or a wall.

use super::*;
use crate::bosses::*;
use crate::enemies::*;
use crate::final_bosses::{FinalBoss, FinalBossKind, update_final_bosses};
use crate::vfx::{HitStop, update_hitstop};
use std::collections::VecDeque;

const AT: Vec2 = Vec2::new(200.0, 100.0);

pub(super) fn target(app: &mut App, name: &str) -> Entity {
    let mut e = app.world_mut().spawn((
        Sprite::default(),
        Transform::from_translation(AT.extend(0.0)),
    ));
    match name {
        "door" => e.insert(InteractiveDoor {
            opened: false,
            broken: false,
            hp: 90,
        }),
        "mook door" => e.insert(MookDoorEntity {
            hp: 20,
            destroyed: false,
            spawned: 0,
            max_mooks: 0,
            timer: 9.0,
        }),
        "mine" => e.insert(LandMine {
            detonating: false,
            exploded: false,
            fuse: 9.0,
        }),
        "truck" => e.insert(MookTruck {
            hp: 90,
            dead: false,
            vel: Vec2::ZERO,
            grounded: true,
            facing: -1.0,
            mooks_spawned: 0,
            max_mooks: 0,
            spawn_timer: 9.0,
            anim_timer: 0.0,
            anim_frame: 0,
        }),
        "terrorcopter" => e.insert(Terrorcopter {
            hp: 90,
            max_hp: 90,
            dead: false,
            crashed: false,
            alerted: false,
            vel: Vec2::ZERO,
            target: AT,
            home: AT,
            facing: -1.0,
            phase: KopterPhase::Hovering,
            phase_timer: 9.0,
            fire_timer: 9.0,
            burst_left: 0,
            bomb_timer: 9.0,
            rotor_time: 0.0,
            smoke_timer: 9.0,
            death_blasts_left: 0,
            death_blast_timer: 0.0,
            hp_bar_spawned: true,
        }),
        "tank" => e.insert(MookTank {
            kind: TankKind::Rocket,
            hp: 90,
            dead: false,
            vel: Vec2::ZERO,
            facing: -1.0,
            fire_timer: 9.0,
            wave_left: 0,
            wave_tick: 0.0,
            anim_timer: 0.0,
            anim_frame: 0,
        }),
        "alarm" => e.insert(AlarmEntity {
            hp: 90,
            destroyed: false,
            alarm_timer: 0.0,
            para_timer: 0.0,
            para_spawned: 0,
        }),
        "turret" => e.insert(WallOfGunsTurret {
            hp: 90,
            destroyed: false,
            base_y: AT.y,
            open_y: AT.y,
            opened: true,
            opening: false,
            shake: 0.0,
            fire_timer: 9.0,
            burst_left: 0,
        }),
        "mech" => e.insert(MookMech {
            state: MechState::EnemyPiloted,
            hp: 90,
            vel: Vec2::ZERO,
            grounded: true,
            facing: 1.0,
            fuel: 1.0,
            fire_timer: 9.0,
            anim_timer: 0.0,
            anim_frame: 0,
            self_destruct_timer: 0.0,
            flash_timer: 0.0,
        }),
        "sandworm" => e.insert(AlienSandwormBoss {
            hp: 90,
            max_hp: 90,
            phase: SandwormPhase::Burrowing,
            pos: AT,
            vel: Vec2::ZERO,
            anchor_y: AT.y,
            timer: 9.0,
            anim_timer: 0.0,
            carve_timer: 0.0,
            trail: VecDeque::new(),
            segments: vec![],
            hp_bar_spawned: true,
            death_blasts: 0,
        }),
        "goliath" => e.insert(FinalBoss {
            kind: FinalBossKind::GoliathMech,
            hp: 90,
            max_hp: 90,
            phase2: false,
            dead: false,
            alerted: false,
            home: AT,
            vel: Vec2::ZERO,
            facing: -1.0,
            attack_timer: 9.0,
            attack_cycle: 0,
            anim_timer: 0.0,
            hp_bar_spawned: true,
            death_blasts: 0,
            death_timer: 0.0,
        }),
        _ => unreachable!(),
    };
    e.id()
}

/// The hero, and a target at `AT`.
fn range(name: &str) -> (App, Entity) {
    let mut app = bro_app(0);
    app.init_resource::<PilotedMech>();
    app.add_systems(
        Update,
        (
            update_hitstop,
            update_hazards_and_doors,
            update_vehicles_and_bosses,
            update_tanks_and_ziplines,
            update_elevators_alarms_and_turrets,
            update_pilotable_mechs,
            update_sandworm_and_mammoth_bosses,
            update_final_bosses,
        )
            .chain()
            .before(update_bullets),
    );
    let target = target(&mut app, name);
    (app, target)
}

/// Blasts of the hero after a shot of `radius` hits a target.
fn blasts(name: &str, radius: f32) -> Vec<Explosion> {
    let (mut app, _) = range(name);
    let def = bro_defs::ProjectileDef {
        class: "Rocket",
        damage: 5,
        explode_range: radius,
        ..bro_defs::BROS[0].projectile
    };
    let shot = app
        .world_mut()
        .spawn((
            Bullet {
                vel: Vec2::ZERO,
                life: 9.0,
                anim_time: 0.0,
                def,
                pierce_left: 1,
                hit_cooldown: 0.0,
            },
            Sprite::default(),
            Transform::from_translation(AT.extend(Z_BULLET)),
        ))
        .id();
    step_app(&mut app, PlayerInput::default());
    assert!(app.world().get_entity(shot).is_err(), "{name} stops it");
    app.world_mut()
        .resource_mut::<Messages<Explosion>>()
        .drain()
        .collect()
}

#[test]
fn an_explosive_shot_explodes_on_everything_that_stops_it() {
    for name in [
        "door",
        "mook door",
        "mine",
        "truck",
        "terrorcopter",
        "tank",
        "alarm",
        "turret",
        "mech",
        "sandworm",
        "goliath",
    ] {
        let seen: Vec<_> = blasts(name, 35.0)
            .iter()
            .map(|b| (b.pos, b.radius, b.damage))
            .collect();
        assert_eq!(seen, [(AT, 35.0, 5)], "{name}");
        assert_eq!(blasts(name, 0.0).len(), 0, "a plain shot at the {name}");
    }
}

/// A blast of 44 px and more freezes the picture for two frames. Whoever stands
/// still in them takes the damage afterwards.
#[test]
fn a_blast_outlasts_the_freeze_that_it_causes() {
    let blast = |name| {
        let (mut app, target) = range(name);
        let world = app.world_mut();
        world.write_message(Explosion {
            pos: AT,
            radius: 44.0,
            damage: 20,
        });
        world.resource_mut::<HitStop>().trigger(0.032);
        for _ in 0..6 {
            step_app(&mut app, PlayerInput::default());
        }
        (app, target)
    };
    for name in ["truck", "tank", "mech", "goliath"] {
        let (app, target) = blast(name);
        let target = app.world().entity(target);
        let hp = match name {
            "truck" => target.get::<MookTruck>().unwrap().hp,
            "tank" => target.get::<MookTank>().unwrap().hp,
            "mech" => target.get::<MookMech>().unwrap().hp,
            _ => target.get::<FinalBoss>().unwrap().hp,
        };
        assert_eq!(hp, 70, "{name}");
    }
    let (app, door) = blast("door");
    assert!(app.world().get_entity(door).is_err());
}
