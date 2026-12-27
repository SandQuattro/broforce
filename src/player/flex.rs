//! The flex of a bro (`GestureElement.Gestures.Flex`).

use super::*;

const ROW: usize = 11;
/// From this bro on the sheets have only eight rows.
const FIRST_WITHOUT_IT: usize = 41;
const LAST_COL: u32 = 23;
/// Another press starts it again from this frame on (`SetGestureAnimation`).
const REPEATS_FROM: u32 = 20;

#[derive(Default)]
pub struct Flex {
    /// `None`: no gesture. It counts on after the last picture.
    frame: Option<u32>,
    time: f32,
}

impl Flex {
    /// `IsFlexing`.
    pub fn is_on(&self) -> bool {
        self.frame.is_some()
    }

    /// `AnimateGesture`. True in the moments in which he shows his muscles.
    pub(super) fn step(&mut self, player: &Player, input: &PlayerInput, t: f32) -> bool {
        let moves = input.move_x != 0.0 || input.move_y != 0.0;
        if input.flex_just_pressed && self.frame.is_none_or(|frame| frame >= REPEATS_FROM) {
            self.frame = Some(0);
            self.time = 0.0;
        } else if input.fire_just_pressed || moves && !input.flex_held {
            self.frame = None;
        }
        let Some(frame) = self
            .frame
            .as_mut()
            .filter(|_| player.action == Action::Idle)
        else {
            return false;
        };
        self.time += t;
        let lasts = match *frame {
            7 | 12 | 19 => 0.24,
            8 | 18 => 0.1,
            _ => 0.0667,
        };
        if self.time < lasts {
            return false;
        }
        self.time -= lasts;
        *frame += 1;
        matches!(*frame, 8 | 18)
    }

    /// The cell of the body of a hero who stands still.
    pub(super) fn body_cell(&self, bro: usize, player: &Player) -> Option<(usize, usize)> {
        let shows = bro < FIRST_WITHOUT_IT && player.action == Action::Idle;
        let frame = self.frame.filter(|_| shows)?;
        Some((frame.min(LAST_COL) as usize, ROW))
    }
}
