//! `Rocket.HitUnits` and `Rocket.Death`: an explosive shot explodes on
//! everything that stops it, and not only on a mook or a wall.

use super::*;
use crate::bosses::*;
use crate::doodads::DoodadSprites;
use crate::enemies::*;
use crate::final_bosses::{FinalBoss, FinalBossKind, update_final_bosses};
use crate::vehicles::tanks::{MookTank, TankKind, spawn_tank, strike_tanks};
use crate::vehicles::trucks::MookTruck;
use crate::vfx::{VfxSprites, spawn_vfx};
use std::collections::VecDeque;

const AT: Vec2 = Vec2::new(200.0, 100.0);

pub(super) fn target(app: &mut App, name: &str) -> Entity {
    if name == "tank" {
        let mut tank = MookTank::new(TankKind::Rocket, (0, 0), AT - Vec2::Y * 12.0);
        tank.hull.hp = 90;
        let world = app.world_mut();
        let tank = spawn_tank(&mut world.commands(), &DoodadSprites::default(), tank, 0.0);
        world.flush();
        return tank;
    }
    let mut e = app.world_mut().spawn((
        Sprite::default(),
        Transform::from_translation(AT.extend(0.0)),
    ));
    match name {
        "truck" => {
            let mut truck = MookTruck::default();
            truck.hp = 90;
            e.insert(truck)
        }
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
            damage_cooldown: 0.0,
            coop_scaled: false,
        }),
        "turret" => e.insert(WallOfGunsTurret {
            hp: 90,
            destroyed: false,
            open_target: 16.0,
            is_saw: false,
            reversed: false,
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
            coop_scaled: false,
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
            damage_cooldown: 0.0,
            damaged_this_frame: false,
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
            update_vehicles_and_bosses,
            strike_tanks,
            update_walls_of_guns,
            update_pilotable_mechs,
            update_sandworm,
            update_mammoth_tank,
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
        "truck",
        "terrorcopter",
        "tank",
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

#[test]
fn a_blast_hurts_everything_that_a_shot_hits() {
    let blast = |name| {
        let (mut app, target) = range(name);
        let world = app.world_mut();
        world.write_message(Explosion {
            pos: AT,
            radius: 44.0,
            damage: 20,
            ..default()
        });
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
            "tank" => target.get::<MookTank>().unwrap().hull.hp,
            "mech" => target.get::<MookMech>().unwrap().hp,
            _ => target.get::<FinalBoss>().unwrap().hp,
        };
        assert_eq!(hp, 70, "{name}");
    }
}

/// Only a few scenes of the original slow the time down, and no blast does: a button
/// pressed right after one counts.
#[test]
fn a_blast_swallows_no_press() {
    let pos = AT + Vec2::X * 400.0;
    for event in [
        VfxEvent::Explosion { pos, radius: 64.0 },
        VfxEvent::NoisyExplosion { pos, radius: 28.0 },
        VfxEvent::BloodBurst {
            pos,
            count: 4,
            big: true,
        },
    ] {
        let name = format!("{event:?}");
        let mut app = bro_app(0);
        app.init_resource::<VfxSprites>();
        app.add_systems(Update, spawn_vfx.after(update_player));
        app.world_mut().write_message(event);
        step_app(&mut app, PlayerInput::default());
        let throw = PlayerInput {
            special_just_pressed: true,
            ..default()
        };
        step_app(&mut app, throw);
        assert!(player_full(&mut app).0.using_special, "{name}");
    }
}
