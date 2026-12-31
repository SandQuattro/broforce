//! Runtime state, hit-box shells, and damage logic for [`BossTankBoss`].

use bevy::prelude::*;

use crate::blows::Shell;

use super::*;

/// Runtime state of `Boss/Boss_Tank` (GR666 / Swiss Army Tank).
#[derive(Component, Debug, Clone)]
pub struct BossTankBoss {
    pub pattern: BossTankPattern,
    pub pos: Vec2,
    pub vel: Vec2,
    pub start_pos: Vec2,
    pub target_pos: Vec2,
    pub ground_height: f32,
    pub settled: bool,
    pub shake_counter: f32,
    pub shake_x: f32,

    pub think_state: i32,
    pub think_counter: f32,

    pub left_hp: i32,
    pub right_hp: i32,
    pub center_hp: i32,
    pub tread_left_hp: i32,
    pub tread_right_hp: i32,
    pub center_immortal: bool,

    pub left_hurt: f32,
    pub right_hurt: f32,
    pub center_hurt: f32,
    pub tread_left_hurt: f32,
    pub tread_right_hurt: f32,

    pub drop_sides_pending: bool,
    pub has_sides: bool,
    pub no_sides_y_offset: f32,
    pub no_sides_yi: f32,

    pub rocket_fire_dir: i32,
    pub rocket_fire_counter: f32,
    pub rocket_fire_index: i32,
    pub airstrike_offset_side: i32,
    pub airstrike_offset_amount: i32,

    pub spawning_mooks: bool,
    pub spawn_mook_counter: f32,
    pub mook_spawn_index: i32,

    pub thruster_counter: f32,
    pub burn_counter: f32,
    pub flying_check_count: u8,

    pub x_pos_index: usize,
    pub current_land_idx: usize,
    pub min_land_idx: usize,

    pub exploding_time: f32,
    pub camera_exploding_time: f32,
    pub exploding_counter: f32,
    pub finished: bool,
    pub finished_counter: f32,
    pub victory_triggered: bool,

    // Smooth visual pose states matching `BossAnimationEngine` clips.
    pub treads_open: f32,
    pub left_cannon_open: f32,
    pub right_cannon_open: f32,
    pub left_cannon_up: f32,
    pub right_cannon_up: f32,
    pub left_recoil: f32,
    pub right_recoil: f32,
    pub(super) left_cannon_pose: CannonPose,
    pub(super) right_cannon_pose: CannonPose,
    pub(super) treads_want_open: bool,

    pub rng: u32,
}

impl BossTankBoss {
    /// `BossTank.GetHealthPercentage`: `(center + left + right) / 380`.
    pub fn health_percentage(&self) -> f32 {
        let sum = self.center_hp.clamp(0, CENTER_MAX_HP)
            + self.left_hp.clamp(0, LEFT_SIDE_MAX_HP)
            + self.right_hp.clamp(0, RIGHT_SIDE_MAX_HP);
        (sum as f32 / TOTAL_BAR_HP).clamp(0.0, 1.0)
    }

    pub(super) fn land_pos_x(&self, idx: usize) -> f32 {
        let clamped = idx.min(LAND_POS_COUNT - 1);
        self.start_pos.x + LAND_POS_STEP * clamped as f32
    }

    pub(super) fn set_pattern(&mut self, next: BossTankPattern) {
        if next == BossTankPattern::Flying && self.pattern != BossTankPattern::Flying {
            self.treads_want_open = true;
            self.left_cannon_pose = CannonPose::Closed;
            self.right_cannon_pose = CannonPose::Closed;
        }
        if next == BossTankPattern::Standing && self.pattern != BossTankPattern::Standing {
            self.treads_want_open = false;
            self.shake_counter = 0.3;
        }
        self.pattern = next;
        self.think_state = -1;
        self.think_counter = 0.01;
    }

    pub(super) fn drop_sides(&mut self) {
        if self.drop_sides_pending || !self.has_sides {
            return;
        }
        self.think_state = -1;
        self.drop_sides_pending = true;
        self.center_immortal = false;
        self.treads_want_open = true;
        self.left_cannon_pose = CannonPose::Closed;
        self.right_cannon_pose = CannonPose::Closed;
        self.set_pattern(BossTankPattern::Flying);
    }

    pub(super) fn active_shells(&self) -> Vec<(HitPart, i32, Shell)> {
        if self.finished {
            return Vec::new();
        }
        let mut out = Vec::with_capacity(5);
        let root = Vec2::new(self.pos.x + self.shake_x, self.pos.y);
        if self.has_sides {
            let tread_shift = (1.0 - self.treads_open) * TREAD_CLOSE_DELTA;
            if self.left_hp > 0 {
                out.push((
                    HitPart::LeftSide,
                    self.left_hp,
                    Shell {
                        center: root + Vec2::new(-41.0, 58.0),
                        half: Vec2::new(16.0, 24.0),
                        round: 0.0,
                    },
                ));
            }
            if self.right_hp > 0 {
                out.push((
                    HitPart::RightSide,
                    self.right_hp,
                    Shell {
                        center: root + Vec2::new(41.0, 58.0),
                        half: Vec2::new(16.0, 24.0),
                        round: 0.0,
                    },
                ));
            }
            if self.tread_left_hp > 0 {
                out.push((
                    HitPart::TreadLeft,
                    self.tread_left_hp,
                    Shell {
                        center: root + Vec2::new(-59.3 + tread_shift, 25.7),
                        half: Vec2::new(18.5, 8.0),
                        round: 0.0,
                    },
                ));
            }
            if self.tread_right_hp > 0 {
                out.push((
                    HitPart::TreadRight,
                    self.tread_right_hp,
                    Shell {
                        center: root + Vec2::new(59.5 - tread_shift, 26.0),
                        half: Vec2::new(18.5, 8.0),
                        round: 0.0,
                    },
                ));
            }
        }
        out.push((
            HitPart::Center,
            self.center_hp.max(1),
            Shell {
                center: root + Vec2::new(0.0, 50.0 + self.no_sides_y_offset),
                half: Vec2::new(25.0, 32.0),
                round: 0.0,
            },
        ));
        out
    }

    pub(super) fn apply_damage(&mut self, part: HitPart, dmg: i32) -> bool {
        let dmg = dmg.max(1);
        match part {
            HitPart::LeftSide if self.has_sides && self.left_hp > 0 => {
                self.left_hp = (self.left_hp - dmg).max(0);
                self.left_hurt = HURT_FLASH_TIME;
                true
            }
            HitPart::RightSide if self.has_sides && self.right_hp > 0 => {
                self.right_hp = (self.right_hp - dmg).max(0);
                self.right_hurt = HURT_FLASH_TIME;
                true
            }
            HitPart::TreadLeft if self.has_sides && self.tread_left_hp > 0 => {
                self.tread_left_hp = (self.tread_left_hp - dmg).max(0);
                self.tread_left_hurt = HURT_FLASH_TIME;
                true
            }
            HitPart::TreadRight if self.has_sides && self.tread_right_hp > 0 => {
                self.tread_right_hp = (self.tread_right_hp - dmg).max(0);
                self.tread_right_hurt = HURT_FLASH_TIME;
                true
            }
            HitPart::Center if !self.finished => {
                if !self.center_immortal && self.center_hp > 0 {
                    self.center_hp = (self.center_hp - dmg).max(0);
                }
                self.center_hurt = HURT_FLASH_TIME;
                true
            }
            _ => false,
        }
    }
}
