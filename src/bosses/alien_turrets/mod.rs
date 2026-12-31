//! `DoodadType.AlienTurrets` (`65`, `activeTheme.alienTurrets[variation]`):
//! - `var = 1`: `Alien Turret Mosquito Hive` (floor-mounted upward hive, launches `AlienMosquito`
//!   with `launchVelocity = (0, 150)` and `FlyInstant(1.0)`).
//! - `var = 4`: `Alien Turret Mosquito Hive Downward` (ceiling-mounted downward hive, launches
//!   `AlienMosquito` with `launchVelocity = (0, -200)` and `FlyDownwards(0.8)`).
//! - `var = 2`: `Door Alien Mouth Concertina` (`DoorOfGuns`, 64 px wide telescoping alien jaws
//!   closing from floor and ceiling with `FollowAveragePosition` tendons, destructible `Motor`s,
//!   and `Teeth`).
//! - `var = 3`: `Door Mouth Concertina Small` (`DoorOfGuns`, 32 px wide telescoping alien jaws).

mod hive;
mod mouth_door;
mod systems;

#[cfg(test)]
pub use hive::AlienMosquitoHive;
#[cfg(test)]
pub use mouth_door::AlienMouthDoor;
pub use systems::{strike_alien_turrets, update_alien_turrets};

use bevy::prelude::*;

use crate::bosses::InteractiveSprites;
use crate::doodads::Z_DOODAD;

const Z_ALIEN_TURRET: f32 = Z_DOODAD + 0.45;
const HURT_TIME: f32 = 0.05;

fn rect_llp(llx: f32, lly: f32, w: f32, h: f32) -> Rect {
    Rect::new(llx, lly - h, llx + w, lly)
}

pub fn spawn_turret(
    commands: &mut Commands,
    sprites: &InteractiveSprites,
    pos: Vec2,
    variation: i32,
    z_seq: f32,
) {
    match variation {
        1 => hive::spawn_mosquito_hive(commands, sprites, pos, false, z_seq),
        2 => mouth_door::spawn_mouth_door(commands, sprites, pos, true, z_seq),
        3 => mouth_door::spawn_mouth_door(commands, sprites, pos, false, z_seq),
        4 => hive::spawn_mosquito_hive(commands, sprites, pos, true, z_seq),
        _ => hive::spawn_mosquito_hive(commands, sprites, pos, false, z_seq),
    }
}
