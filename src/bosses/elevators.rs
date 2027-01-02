//! `Elevator`: a cabin in the shaft of a house, with a button for each way.

use bevy::prelude::*;
use bevy::sprite::SpriteImageMode;

use super::InteractiveSprites;
use crate::alarms::touch_switch;
use crate::assets::bro_audio;
use crate::audio::{Sfx, emit_sfx};
use crate::coop::InputsMut;
use crate::decor::layer;
use crate::doodads::HeroPlace;
use crate::flame_worm::enemy_step;
use crate::parallax::TILE;
use crate::player::PlayerFeedback;
use crate::scenes::Role;
use crate::terrain::{OneWayPlatform, TerrainGrid};
use crate::vehicles::{Engine, Roofs};
use crate::vfx::{VfxEvent, emit_vfx};
use crate::villagers::{Bubble, GUN, Z_BUBBLE, spawn_bubble};

const SPEED: f32 = 120.0;
/// `SpriteSM.offset` of the picture. The other places are from the middle of the
/// cell too.
const PICTURE: Vec2 = Vec2::new(-1.0, 17.0);
/// `Floor` and `Ceiling` with their colliders.
const SLABS: [f32; 2] = [-10.0, 37.5];
const SLAB_HALF: Vec2 = Vec2::new(24.0, 2.5);
/// `SwitchUp` and `SwitchDown`.
const SWITCHES: [(f32, Vec2); 2] = [(UP, Vec2::new(-16.5, -2.0)), (DOWN, Vec2::new(16.5, -2.0))];
const UP: f32 = 1.0;
const DOWN: f32 = -1.0;
/// Seen from its switch. The bubble hangs 5 px lower than its prefab.
const BUBBLE: Vec2 = Vec2::new(0.5, 14.0 - 5.0);
/// The lower end of the wires.
const WIRES: f32 = 51.5;
/// `elevatorTop`, `elevatorBottom`, and where the rays of `CheckPosition` start.
const TOP: f32 = 41.0;
const BOTTOM: f32 = -11.0;
const RAYS: [f32; 2] = [-17.0, 17.0];

const ENGINE: Engine = Engine {
    clip: bro_audio::WORLD_ELEVATOR_LOOP[0],
    volume: 0.2,
    pitch: 1.0,
    near: 1.0,
    far: 320.0,
    runs: false,
};

#[derive(Component)]
#[require(Engine = ENGINE)]
pub struct Elevator {
    /// The rows at which it stops: the first ones over the ground beside the shaft.
    storeys: Vec<i32>,
    /// `ceilingY` and `floorY`.
    ceiling: f32,
    floor: f32,
    target: f32,
    speed: f32,
    wires: Entity,
    bubbles: [Entity; 2],
    /// The way that somebody has asked for.
    called: Option<f32>,
}

/// The ropes over an [`Elevator`].
#[derive(Component)]
pub struct Wires;

impl Elevator {
    /// `GoUp` of an event.
    pub fn send_up(&mut self) {
        self.called = Some(UP);
    }

    /// `GoDown` of an event.
    pub fn send_down(&mut self) {
        self.called = Some(DOWN);
    }

    /// `GoUpRPC` and `GoDownRPC`: the next floor on the way, or the end of the
    /// shaft.
    fn next_stop(&self, y: f32, way: f32) -> f32 {
        let has_room = |y: f32| {
            if way == UP {
                y + 16.0 <= self.ceiling - 32.0
            } else {
                y - 32.0 >= self.floor + 8.0
            }
        };
        let (mut stop, mut row) = (y, row_of(y));
        while has_room(stop) {
            stop += way * TILE;
            row += way as i32;
            if self.storeys.contains(&row) {
                break;
            }
        }
        stop
    }
}

fn row_of(y: f32) -> i32 {
    ((y + TILE * 0.5) / TILE).floor() as i32
}

/// `CheckPosition`: the end of the shaft above and below.
fn shaft(grid: &TerrainGrid, at: Vec2) -> (f32, f32) {
    /// `ceilingY` and `floorY` without anything there.
    const SKY: f32 = 10000.0;
    const PIT: f32 = -10.0;
    let height = grid.height as i32;
    let above = |x: f32| {
        let col = row_of(at.x + x);
        let mut rows = row_of(at.y + TOP) + 1..height;
        let row = rows.find(|&row| grid.is_solid(col, row))?;
        Some(row as f32 * TILE - TILE * 0.5)
    };
    let below = |x: f32| {
        let col = row_of(at.x + x);
        let mut rows = (0..row_of(at.y + BOTTOM)).rev();
        let row = rows.find(|&row| grid.is_solid(col, row))?;
        Some(row as f32 * TILE + TILE * 0.5)
    };
    let [left, right] = RAYS.map(above);
    let ceiling = left.map_or(SKY, |left| right.map_or(left, |right| right.max(left)));
    let floor = RAYS.into_iter().filter_map(below).fold(PIT, f32::max);
    (ceiling, floor)
}

pub(super) fn spawn(
    commands: &mut Commands,
    sprites: &InteractiveSprites,
    grid: &TerrainGrid,
    cell: (i32, i32),
) {
    let at = Vec2::new(cell.0 as f32, cell.1 as f32) * TILE;
    let z = layer(11.0);
    let (ceiling, floor) = shaft(grid, at);
    let part = |rect: Rect, place: Vec2, depth: f32| {
        let sprite = Sprite {
            image: sprites.city_elevator.clone(),
            rect: Some(rect),
            ..default()
        };
        let place = Transform::from_translation(place.extend(layer(depth) - z));
        (sprite, place)
    };
    let images = [&sprites.up_bubble, &sprites.down_bubble];
    let bubbles = [0, 1].map(|i| {
        let bottom = (SWITCHES[i].1 + BUBBLE).extend(Z_BUBBLE - z);
        spawn_bubble(commands, images[i].clone(), &GUN, bottom)
    });
    let ropes = Sprite {
        image: sprites.elevator_wires.clone(),
        image_mode: SpriteImageMode::Tiled {
            tile_x: false,
            tile_y: true,
            stretch_value: 1.0,
        },
        ..default()
    };
    let place = Transform::from_xyz(0.0, 0.0, layer(11.4) - z);
    let mut wires = commands.spawn((Wires, ropes, place));
    let is_ground = |x, y| grid.is_block_solid_terrain(x, y);
    let is_storey = |row: &i32| {
        let mut sides = [cell.0 - 2, cell.0 + 2].into_iter();
        sides.any(|col| is_ground(col, row - 1) && !is_ground(col, *row))
    };
    let elevator = Elevator {
        storeys: (0..grid.height as i32).filter(is_storey).collect(),
        ceiling,
        floor,
        target: at.y,
        speed: 0.0,
        wires: wires.id(),
        bubbles,
        called: None,
    };
    let (mut sprite, mut place) = (Sprite::default(), place);
    hang_wires(&elevator, at.y, &mut sprite, &mut place);
    wires.insert(place).entry::<Sprite>().and_modify({
        let size = sprite.custom_size;
        move |mut sprite| sprite.custom_size = size
    });
    let wires = wires.id();
    let mut cabin = commands.spawn((
        elevator,
        Role(cell),
        slabs(at),
        Transform::from_translation(at.extend(z)),
        Visibility::Inherited,
    ));
    cabin.with_children(|cabin| {
        cabin.spawn(part(Rect::new(0.0, 36.0, 64.0, 128.0), PICTURE, 11.0));
        for (i, y) in SLABS.into_iter().enumerate() {
            let bottom = [112.0, 64.0][i];
            let strip = Rect::new(0.0, bottom - 5.0, 64.0, bottom);
            cabin.spawn(part(strip, Vec2::new(PICTURE.x, y), -5.0));
        }
        for (i, (_, at)) in SWITCHES.into_iter().enumerate() {
            let left = i as f32 * 22.0;
            cabin.spawn(part(Rect::new(left, 0.0, left + 11.0, 16.0), at, 10.0));
        }
    });
    cabin.add_children(&[bubbles[0], bubbles[1], wires]);
}

fn slabs(at: Vec2) -> Roofs {
    let slab = |y: f32| OneWayPlatform {
        min_x: at.x - SLAB_HALF.x,
        max_x: at.x + SLAB_HALF.x,
        top: at.y + y + SLAB_HALF.y,
        is_floor: true,
    };
    Roofs(SLABS.map(slab).into())
}

/// `SetElevatorWires` for a cabin at the height `y`.
fn hang_wires(elevator: &Elevator, y: f32, sprite: &mut Sprite, tf: &mut Transform) {
    let length = (elevator.ceiling - y - WIRES).max(0.0);
    sprite.custom_size = Some(Vec2::new(64.0, length));
    tf.translation.y = WIRES + length * 0.5;
}

/// `MobileSwitch` of the two buttons.
pub fn press_elevator_buttons(
    mut inputs: InputsMut,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    hero: HeroPlace,
    mut elevators: Query<(&mut Elevator, &Transform)>,
    mut bubbles: Query<&mut Bubble>,
) {
    for (mut elevator, tf) in &mut elevators {
        for (i, (way, at)) in SWITCHES.into_iter().enumerate() {
            let at = tf.translation.truncate() + at;
            for hero in hero.all() {
                let bubble = bubbles.get_mut(elevator.bubbles[i]).ok();
                if touch_switch(at, hero, bubble, &mut inputs) {
                    emit_sfx(&mut sfx, Sfx::AlarmSwitch);
                    emit_vfx(&mut vfx, VfxEvent::PuffRing { pos: at });
                    elevator.called = Some(way);
                }
            }
        }
    }
}

/// `Elevator.Update`.
#[allow(clippy::type_complexity)]
pub fn run_elevators(
    time: Res<Time>,
    mut fb: PlayerFeedback,
    mut elevators: Query<(&mut Elevator, &mut Engine, &mut Roofs, &mut Transform)>,
    mut wires: Query<(&mut Sprite, &mut Transform), (With<Wires>, Without<Elevator>)>,
) {
    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    for (mut elevator, mut engine, mut roofs, mut tf) in &mut elevators {
        let y = &mut tf.translation.y;
        if let Some(way) = elevator.called.take()
            && elevator.speed == 0.0
        {
            elevator.target = elevator.next_stop(*y, way);
            if elevator.target != *y {
                elevator.speed = way * SPEED * 0.25;
                engine.runs = true;
                emit_sfx(&mut fb.sfx, Sfx::ElevatorStart);
                if let Some(camera) = fb.shake.as_deref_mut() {
                    camera.add(0.25);
                }
            }
        }
        if elevator.speed == 0.0 {
            continue;
        }
        let way = elevator.speed.signum();
        let pitch = if way == UP { 6.0 } else { 4.0 };
        engine.pitch = engine.pitch.lerp(pitch, (dt * 5.0).min(1.0));
        elevator.speed = elevator.speed.lerp(way * SPEED, (dt * 15.0).min(1.0));
        *y += elevator.speed * dt;
        if (*y - elevator.target) * way >= 0.0 {
            *y = elevator.target;
            elevator.speed = 0.0;
            engine.runs = false;
            engine.pitch = 0.01;
            emit_sfx(&mut fb.sfx, Sfx::ElevatorStop);
            if let Some(camera) = fb.shake.as_deref_mut() {
                camera.add(0.3);
            }
        }
        *roofs = slabs(tf.translation.truncate());
        if let Ok((mut sprite, mut place)) = wires.get_mut(elevator.wires) {
            hang_wires(&elevator, tf.translation.y, &mut sprite, &mut place);
        }
    }
}
