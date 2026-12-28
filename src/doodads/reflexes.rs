//! What a soldier does without a thought: how he pulls the trigger, flinches from a
//! bullet, and looks round while he is suspicious.

use super::mook_kinds::MookKind;

/// `MookTrooper.FireWeapon`: how soon after a shot the next one makes him pause.
const BURST: f32 = 0.4;
const TROOPER_PAUSE: f32 = 0.6;
/// `MookBazooka.FireWeapon`.
const ROCKET_PAUSE: f32 = 1.4;
/// `hurtStumbleFrames` of a trooper, `hurtFrames` and `hurtStumbleFrames` of a big
/// guy, and `hurtStumbleFireDelay`.
const STUMBLES: i32 = 7;
const BIG_GUY_FLINCHES: i32 = 4;
const NUMB_TIME: f32 = 0.15;
/// `xIBlast` of one who is hurt.
const PUSH: f32 = 30.0;
/// `lookAroundFrames` at the start, after a movement, and at the end of a round.
const LOOKS_AT_FIRST: i32 = -28;
const LOOKS_AFTER_MOVE: i32 = -5;
const LOOKS: i32 = 28;
/// `MookGrenadier.AnimateThrowingHeldObject`: 8 frames, the grenade flies at the sixth.
const TOSS_FRAME: f32 = 0.045;
const TOSS_FRAMES: f32 = 8.0;
const LETS_GO: f32 = TOSS_FRAME * 5.0;

#[derive(Clone, Copy, Debug)]
pub struct Reflexes {
    /// `wasFire`.
    holds: bool,
    /// `fireCounter`, and what is left of [`BURST`] after `lastFireTime`.
    counter: f32,
    burst: f32,
    /// `hurtStumbleFrames`, `hurtFrames`, and `hurtStumbleFireDelay`.
    stumble: i32,
    hurt: i32,
    numb: f32,
    /// `lookAroundFrames`.
    look: i32,
    /// `usingGrenade`, and for how long.
    toss: Option<f32>,
}

impl Default for Reflexes {
    fn default() -> Self {
        Self {
            holds: false,
            counter: 0.0,
            burst: 0.0,
            stumble: 0,
            hurt: 0,
            numb: 0.0,
            look: LOOKS_AT_FIRST,
            toss: None,
        }
    }
}

/// A frame of the body sheet for one who stands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub cell: (usize, usize),
    pub frame_time: f32,
    /// The arms are in the body sheet.
    pub hides_gun: bool,
}

impl Reflexes {
    /// `StartFiring`, `RunFiring`, and `UseFire`: whether a shot leaves his gun. `delay`
    /// is `fireDelay`. Nobody shoots outside the picture.
    pub fn pull(
        &mut self,
        kind: MookKind,
        (holds, is_in_picture): (bool, bool),
        delay: &mut f32,
        dt: f32,
    ) -> bool {
        self.burst -= dt;
        self.numb -= dt;
        let is_new = holds && !self.holds;
        self.holds = holds;
        if kind == MookKind::Grenadier {
            let Some(before) = self.toss else {
                self.toss = is_new.then_some(0.0);
                return false;
            };
            let time = before + dt;
            self.toss = (time < TOSS_FRAME * TOSS_FRAMES).then_some(time);
            return before < LETS_GO && time >= LETS_GO;
        }
        let rate = if kind == MookKind::BigGuy { 0.07 } else { 0.17 };
        if is_new && *delay <= 0.0 {
            self.counter = rate;
        }
        if self.stumble > 0 && kind.is_trooper() || self.numb > 0.0 {
            return false;
        }
        *delay -= dt;
        if !holds || *delay > 0.0 {
            return false;
        }
        self.counter += dt;
        if self.counter < rate {
            return false;
        }
        self.counter -= rate;
        if !is_in_picture {
            return false;
        }
        if kind == MookKind::Bazooka {
            *delay = ROCKET_PAUSE;
        } else if kind.is_trooper() && self.burst > 0.0 {
            *delay = TROOPER_PAUSE;
        }
        self.burst = BURST;
        true
    }

    /// `MookTrooper.Damage` and `MookBigGuy.Damage` of one who stands still and survives
    /// a bullet, a blade, or a blast. Returns `xIBlast` without its side.
    pub fn flinch(&mut self, kind: MookKind, hp: i32, damage: i32) -> f32 {
        if kind.is_trooper() {
            self.stumble = STUMBLES;
            return PUSH;
        }
        let is_weak = hp <= kind.health() / 2;
        if is_weak || damage >= 10 {
            (self.stumble, self.hurt) = (BIG_GUY_FLINCHES, 0);
            self.numb = NUMB_TIME;
        } else {
            self.hurt = BIG_GUY_FLINCHES;
        }
        if is_weak { PUSH } else { 0.0 }
    }

    /// `usingGrenade`.
    pub fn tosses(&self) -> bool {
        self.toss.is_some()
    }

    /// `MookGrenadier.AnimateJumping`.
    pub fn drop_toss(&mut self) {
        self.toss = None;
    }

    /// `hurtStumbleFrames`.
    pub fn stumbles(&self) -> bool {
        self.stumble > 0
    }

    /// `ChangeFrame`. True when he has just stopped stumbling.
    pub fn next_frame(&mut self, kind: MookKind, stands: bool, is_curious: bool) -> bool {
        if !stands && !kind.is_trooper() {
            (self.stumble, self.hurt) = (0, 0);
        }
        let did_stumble = self.stumble > 0;
        if !stands || self.stumble > 0 {
            self.look = LOOKS_AFTER_MOVE;
        } else if is_curious {
            if self.look > LOOKS {
                self.look = 0;
            }
            self.look += 1;
        }
        self.hurt = (self.hurt - 1).max(0);
        self.stumble -= i32::from(self.stumble > 0);
        did_stumble && self.stumble == 0
    }

    /// `AnimateActualIdleFrames`.
    pub fn pose(&self, kind: MookKind, is_curious: bool) -> Option<Pose> {
        let flinches = |first: i32, frames: i32, left: i32, hides_gun: bool| Pose {
            cell: ((first + frames - left) as usize, 6),
            frame_time: 0.033,
            hides_gun,
        };
        if let Some(time) = self.toss {
            return Some(Pose {
                cell: (17 + (time / TOSS_FRAME) as usize, 4),
                frame_time: TOSS_FRAME,
                hides_gun: true,
            });
        }
        if kind.is_trooper() {
            if self.stumble > 0 {
                return Some(flinches(20, STUMBLES, self.stumble, true));
            }
            return is_curious.then(|| Pose {
                cell: (self.look.clamp(0, 9) as usize, 7),
                frame_time: 0.0667,
                hides_gun: false,
            });
        }
        if self.stumble > 0 {
            return Some(flinches(24, BIG_GUY_FLINCHES, self.stumble, true));
        }
        (self.hurt > 0).then(|| flinches(20, BIG_GUY_FLINCHES, self.hurt, false))
    }
}

/// `MookSuicide.AnimateSpecial2`: he smokes, and holds the smoke for a second.
pub fn smoking(time: f32) -> Pose {
    const FRAME_TIME: f32 = 0.045;
    let goes_on = (time - 1.0) / FRAME_TIME + 1.0;
    let frame = (time / FRAME_TIME).min(9.0).max(goes_on);
    Pose {
        cell: ((frame as usize).min(16), 7),
        frame_time: FRAME_TIME,
        hides_gun: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;

    /// The times of the shots of one who holds the trigger for `held` seconds.
    fn shots(kind: MookKind, reflexes: &mut Reflexes, delay: &mut f32, held: f32) -> Vec<f32> {
        let frames = 0..(held * 60.0).round() as i32;
        let shots = frames.filter(|_| reflexes.pull(kind, (true, true), delay, DT));
        shots.map(|frame| frame as f32 * DT).collect()
    }

    fn assert_near(a: &[f32], b: &[f32]) {
        assert_eq!(a.len(), b.len(), "{a:?}");
        assert!(a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.06), "{a:?}");
    }

    #[test]
    fn a_trooper_pauses_after_two_quick_shots() {
        let shots = |held| shots(MookKind::Regular, &mut Reflexes::default(), &mut 0.0, held);
        assert_near(&shots(0.06), &[0.0]);
        assert_near(
            &shots(3.0),
            &[0.0, 0.17, 0.94, 1.11, 1.88, 2.05, 2.82, 2.98],
        );
    }

    /// `lastFireTime` counts for two short attacks, too.
    #[test]
    fn two_attacks_in_a_row_make_a_trooper_pause() {
        for (rest, waits) in [(0.27, true), (0.45, false)] {
            let (mut reflexes, mut delay) = (Reflexes::default(), 0.0);
            shots(MookKind::Jetpack, &mut reflexes, &mut delay, 0.06);
            for _ in 0..(rest * 60.0) as i32 {
                reflexes.pull(MookKind::Jetpack, (false, true), &mut delay, DT);
            }
            assert_near(
                &shots(MookKind::Jetpack, &mut reflexes, &mut delay, 0.06),
                &[0.0],
            );
            assert_eq!(delay > 0.0, waits, "{rest}");
            reflexes.pull(MookKind::Jetpack, (false, true), &mut delay, DT);
            // He does not make up for the attack that he has missed.
            let missed = shots(MookKind::Jetpack, &mut reflexes, &mut delay, 0.06);
            assert_eq!(missed.is_empty(), waits);
        }
    }

    #[test]
    fn a_big_guy_fires_without_a_pause_and_a_bazooka_once() {
        let shots = |kind, held| shots(kind, &mut Reflexes::default(), &mut 0.0, held);
        assert_eq!(shots(MookKind::BigGuy, 1.2).len(), 18);
        assert_near(&shots(MookKind::Bazooka, 1.5), &[0.0]);
        assert_near(&shots(MookKind::Grenadier, 1.5), &[0.225]);
    }

    #[test]
    fn nobody_shoots_outside_the_picture_and_a_hurt_one_not_at_once() {
        for kind in [MookKind::Regular, MookKind::BigGuy] {
            let (mut reflexes, mut delay) = (Reflexes::default(), 0.0);
            for _ in 0..60 {
                assert!(!reflexes.pull(kind, (true, false), &mut delay, DT));
            }
            assert!(delay <= 0.0);
            reflexes.flinch(kind, 1, 1);
            let shots = shots(kind, &mut reflexes, &mut delay, 0.25);
            if kind == MookKind::BigGuy {
                assert!((0.13..0.22).contains(&shots[0]), "{shots:?}");
            } else {
                assert!(shots.is_empty(), "as long as he stumbles");
            }
            for _ in 0..10 {
                reflexes.next_frame(kind, true, false);
                reflexes.pull(kind, (false, true), &mut delay, DT);
            }
            assert!(reflexes.pull(kind, (true, true), &mut delay, DT));
        }
    }

    /// The columns that he goes through from now on.
    fn columns(reflexes: &mut Reflexes, kind: MookKind, is_curious: bool) -> Vec<usize> {
        let mut columns = vec![];
        while let Some(pose) = reflexes.pose(kind, is_curious) {
            columns.push(pose.cell.0);
            reflexes.next_frame(kind, true, is_curious);
            if columns.len() > 100 {
                break;
            }
        }
        columns
    }

    #[test]
    fn a_hurt_one_flinches() {
        let mut reflexes = Reflexes::default();
        assert_eq!(reflexes.flinch(MookKind::Regular, 1, 1), PUSH);
        let pose = reflexes.pose(MookKind::Regular, true).unwrap();
        assert!(pose.hides_gun && pose.cell.1 == 6);
        let cols = columns(&mut reflexes, MookKind::Regular, false);
        assert_eq!(cols, [20, 21, 22, 23, 24, 25, 26]);
        // A big guy feels only a hard blow or one of the last.
        for (hp, damage, push, first, hides_gun) in [
            (20, 3, 0.0, 20, false),
            (20, 10, 0.0, 24, true),
            (12, 3, PUSH, 24, true),
        ] {
            assert_eq!(reflexes.flinch(MookKind::BigGuy, hp, damage), push);
            let pose = reflexes.pose(MookKind::BigGuy, false).unwrap();
            assert_eq!(pose.hides_gun, hides_gun);
            let cols = columns(&mut reflexes, MookKind::BigGuy, false);
            assert_eq!(cols, [first, first + 1, first + 2, first + 3]);
        }
    }

    #[test]
    fn only_a_trooper_stumbles_on_while_he_walks() {
        for (kind, stumbles) in [(MookKind::Regular, true), (MookKind::BigGuy, false)] {
            let mut reflexes = Reflexes::default();
            reflexes.flinch(kind, 1, 1);
            reflexes.next_frame(kind, false, false);
            assert_eq!(reflexes.stumbles(), stumbles, "{kind:?}");
        }
    }

    /// `lookAroundFrames`.
    #[test]
    fn a_curious_trooper_looks_round() {
        let mut reflexes = Reflexes::default();
        let cols = columns(&mut reflexes, MookKind::Regular, true);
        assert!(cols[..29].iter().all(|col| *col == 0));
        let round: Vec<usize> = (1..=9).chain([9; 20]).collect();
        assert_eq!(cols[29..58], round);
        assert_eq!(cols[58..67], [1, 2, 3, 4, 5, 6, 7, 8, 9]);
        reflexes.next_frame(MookKind::Regular, false, true);
        let cols = columns(&mut reflexes, MookKind::Regular, true);
        assert_eq!(cols[..8], [0, 0, 0, 0, 0, 0, 1, 2]);
        for kind in [MookKind::Grenadier, MookKind::BigGuy] {
            assert_eq!(Reflexes::default().pose(kind, true), None);
        }
    }

    /// `AnimateSpecial2`: `special2Frame` 9 lasts a second longer.
    #[test]
    fn a_smoker_holds_the_smoke() {
        for (time, col) in [
            (0.0, 0),
            (0.044, 0),
            (0.046, 1),
            (0.4, 8),
            (0.41, 9),
            (1.4, 9),
            (1.41, 10),
            (1.5, 12),
            (9.0, 16),
        ] {
            assert_eq!(smoking(time).cell, (col, 7), "{time}");
        }
    }
}
