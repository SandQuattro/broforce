//! `GiantElevator`: the lift with which the hero leaves the level of the aliens.
//! Under it is nothing but the edge of the level, so it never stops.

use bevy::prelude::*;

use super::InteractiveSprites;
use crate::alarms::touch_switch;
use crate::assets::bro_audio;
use crate::audio::{Sfx, emit_sfx};
use crate::decor::layer;
use crate::doodads::HeroPlace;
use crate::extraction::ExtractionState;
use crate::flame_worm::enemy_step;
use crate::input::PlayerInput;
use crate::player::PlayerFeedback;
use crate::terrain::OneWayPlatform;
use crate::vehicles::{Engine, Roofs};
use crate::vfx::{CameraShake, VfxEvent, emit_vfx};
use crate::villagers::{Bubble, GUN, Z_BUBBLE, spawn_bubble};

/// Down to the right.
const SPEED: Vec2 = Vec2::new(33.0, -33.0);
/// `victoryDelay`.
const END_DELAY: f32 = 0.75;

/// `SpriteSM.offset` of the picture. The other places are from the middle of the
/// cell too.
const PICTURE: Vec2 = Vec2::new(-1.0, -7.0);
const SWITCH: Vec2 = Vec2::new(-0.5, 34.0);
/// The bubble hangs 5 px lower than its prefab.
const BUBBLE: Vec2 = Vec2::new(0.0, 48.0 - 5.0);
const ROTORS: [f32; 2] = [-48.5, 48.5];
const ROTOR_Y: f32 = -21.5;
/// The three colliders `Floor`, side by side.
const FLOOR_HALF: f32 = 72.0;
const FLOOR_TOP: f32 = 24.0;
/// The rails that one sees before the edge of the level, and which of the two
/// pictures they have.
const RAILS: [(f32, f32, usize); 8] = [
    (-17.2, -53.9, 0),
    (80.0, -53.9, 0),
    (54.1, -123.3, 1),
    (148.4, -122.3, 0),
    (120.4, -192.2, 0),
    (220.0, -192.2, 1),
    (188.2, -261.3, 0),
    (256.8, -330.8, 0),
];

const ENGINE: Engine = Engine {
    clip: bro_audio::WORLD_ELEVATOR_LOOP[0],
    volume: 0.2,
    pitch: 1.0,
    near: 1.0,
    far: 320.0,
    runs: false,
};
const FULL_PITCH: f32 = 4.0;

#[derive(Component)]
#[require(Engine = ENGINE)]
pub struct GiantElevator {
    vel: Vec2,
    is_moving: bool,
    bubble: Entity,
}

pub(super) fn spawn(commands: &mut Commands, sprites: &InteractiveSprites, at: Vec2) {
    let part = |rect: Rect| Sprite {
        image: sprites.giant_elevator.clone(),
        rect: Some(rect),
        ..default()
    };
    for (i, (x, y, picture)) in RAILS.into_iter().enumerate() {
        let left = picture as f32 * 96.0;
        let place = at + Vec2::new(x - 1.0, y);
        commands.spawn((
            part(Rect::new(left, 128.0, left + 96.0, 240.0)),
            Transform::from_translation(place.extend(layer(8.2 + i as f32 * 0.01))),
        ));
    }
    let z = layer(8.0);
    let bubble = BUBBLE.extend(Z_BUBBLE - z);
    let bubble = spawn_bubble(commands, sprites.down_bubble.clone(), &GUN, bubble);
    let elevator = GiantElevator {
        vel: Vec2::ZERO,
        is_moving: false,
        bubble,
    };
    let mut car = commands.spawn((
        elevator,
        roof(at),
        Transform::from_translation(at.extend(z)),
        Visibility::Inherited,
    ));
    car.with_children(|car| {
        let mut show = |rect, place: Vec2, depth| {
            car.spawn((
                part(rect),
                Transform::from_translation(place.extend(layer(depth) - z)),
            ));
        };
        show(Rect::new(0.0, 36.0, 160.0, 132.0), PICTURE, 8.0);
        show(Rect::new(22.0, 0.0, 35.0, 16.0), SWITCH, 7.5);
        for x in ROTORS {
            let rotor = Rect::new(192.0, 146.0, 234.0, 188.0);
            show(rotor, Vec2::new(x - 1.0, ROTOR_Y), 8.1);
        }
    });
    car.add_child(bubble);
}

fn roof(at: Vec2) -> Roofs {
    Roofs(vec![OneWayPlatform {
        min_x: at.x - FLOOR_HALF,
        max_x: at.x + FLOOR_HALF,
        top: at.y + FLOOR_TOP,
        is_floor: true,
    }])
}

/// `GiantElevator.GoDown`.
#[allow(clippy::too_many_arguments)]
pub fn press_elevator(
    mut input: ResMut<PlayerInput>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mut shake: Option<ResMut<CameraShake>>,
    hero: HeroPlace,
    mut elevators: Query<(&mut GiantElevator, &mut Engine, &Transform)>,
    mut bubbles: Query<&mut Bubble>,
    mut end: ResMut<ExtractionState>,
) {
    let Some(hero) = hero.feet() else {
        return;
    };
    for (mut elevator, mut engine, tf) in &mut elevators {
        let at = tf.translation.truncate() + SWITCH;
        let bubble = bubbles.get_mut(elevator.bubble).ok();
        if !touch_switch(at, hero, bubble, &mut input) {
            continue;
        }
        emit_sfx(&mut sfx, Sfx::AlarmSwitch);
        emit_vfx(&mut vfx, VfxEvent::PuffRing { pos: at });
        if elevator.is_moving {
            continue;
        }
        elevator.is_moving = true;
        elevator.vel = SPEED * 0.25;
        engine.runs = true;
        end.finish_in(END_DELAY);
        emit_sfx(&mut sfx, Sfx::ElevatorStart);
        if let Some(camera) = shake.as_deref_mut() {
            camera.add(0.25);
        }
    }
}

pub fn run_giant_elevator(
    time: Res<Time>,
    fb: PlayerFeedback,
    mut elevators: Query<(&mut GiantElevator, &mut Engine, &mut Roofs, &mut Transform)>,
) {
    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    for (mut elevator, mut engine, mut roofs, mut tf) in &mut elevators {
        if !elevator.is_moving {
            continue;
        }
        elevator.vel = elevator.vel.lerp(SPEED, (dt * 15.0).min(1.0));
        engine.pitch = engine.pitch.lerp(FULL_PITCH, dt * 5.0);
        tf.translation += (elevator.vel * dt).extend(0.0);
        *roofs = roof(tf.translation.truncate());
    }
}
