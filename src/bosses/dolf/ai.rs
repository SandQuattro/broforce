//! `DolfLundgrenAI` decision-making, revive reaction, and airstrike queue setup.

use bevy::prelude::*;

use crate::parallax::TILE;
use crate::terrain::TerrainGrid;

use super::{
    ATTACK_TIME, DolfAction, DolfBoss, SPECIAL_ACTION_TIME, has_ground_column, is_visible,
};

pub(super) fn start_bombardment(boss: &mut DolfBoss, hero_feet: Option<Vec2>) {
    boss.bombardment_counter = 0.0;
    boss.bombardment_positions.clear();
    let Some(hero) = hero_feet else {
        return;
    };
    if (hero.x - boss.feet.x).abs() > 300.0 || (hero.y - boss.feet.y).abs() > 300.0 {
        return;
    }
    for i in -5..=5 {
        boss.bombardment_positions
            .push_back(hero + Vec2::new(i as f32 * 48.0, 0.0));
    }
}

pub(super) fn do_alerted_think(
    boss: &mut DolfBoss,
    grid: &TerrainGrid,
    hero_feet: Option<Vec2>,
    cam: Vec2,
) {
    if !is_visible(cam, boss.feet + Vec2::Y * 10.0, 36.0, 36.0) {
        boss.action_queue.push_back(DolfAction::Wait(0.3));
        return;
    }
    let col = ((boss.feet.x + TILE * 0.5) / TILE).floor() as i32;
    let row = ((boss.feet.y + TILE * 0.5) / TILE).floor() as i32;
    let too_close = hero_feet
        .is_some_and(|h| (h.x - boss.feet.x).abs() < 36.0 && (h.y - boss.feet.y).abs() < 36.0);
    if too_close && boss.rand_unit() < 0.55 {
        boss.super_jumping = true;
        boss.jump_charge_counter = 0.3;
        let r1 = boss.rand_unit();
        let target_col = if r1 < 0.8 {
            col
        } else if has_ground_column(grid, boss.feet.x - 32.0) && boss.rand_unit() < 0.8 {
            col - 1
        } else {
            col + 1
        };
        boss.action_queue.push_back(DolfAction::UseSpecial2 {
            target_col,
            target_row: row + 6,
            duration: 2.5,
        });
        return;
    }

    if let Some(hero) = hero_feet {
        let hero_on_facing = (hero.x - boss.feet.x) * boss.facing >= 0.0;
        if !hero_on_facing {
            if hero.x < boss.feet.x {
                boss.action_queue.push_back(DolfAction::FaceLeft(0.1));
            } else {
                boss.action_queue.push_back(DolfAction::FaceRight(0.1));
            }
            let wait = 0.5 + boss.rand_unit() * 0.5;
            boss.action_queue.push_back(DolfAction::Wait(wait));
            return;
        }
    }

    let dir = boss.facing.signum() as i32;
    let wall_ahead_low = grid.is_solid(col + dir, row) || grid.is_solid(col + dir * 2, row);
    let wall_ahead_hi = grid.is_solid(col + dir, row + 1) || grid.is_solid(col + dir * 2, row + 1);
    if !wall_ahead_low && !wall_ahead_hi && boss.rand_unit() < 0.5 {
        boss.action_queue
            .push_back(DolfAction::UseSpecial(SPECIAL_ACTION_TIME));
        let wait = 0.75 + boss.rand_unit() * 0.75;
        boss.action_queue.push_back(DolfAction::Wait(wait));
        return;
    }

    if boss.rand_unit() < 0.6 {
        boss.action_queue.push_back(DolfAction::Fire(ATTACK_TIME));
        let wait = 0.75 + boss.rand_unit() * 0.75;
        boss.action_queue.push_back(DolfAction::Wait(wait));
        return;
    }

    boss.possible_move_back_count += 1;
    let hero_near_150 = hero_feet
        .is_some_and(|h| (h.x - boss.feet.x).abs() < 150.0 && (h.y - boss.feet.y).abs() < 150.0);
    if (boss.possible_move_back_count % 2 == 1 && hero_near_150) || boss.damage_pressure > 32 {
        if boss.damage_pressure > 32 {
            boss.damage_pressure = 0;
        }
        if has_ground_column(grid, boss.center_x + 176.0)
            || has_ground_column(grid, boss.center_x + 192.0)
        {
            boss.center_x += 96.0;
        }
    }

    boss.move_count += 1;
    let target_x = match boss.move_count % 4 {
        0 => boss.center_x - 64.0,
        1 => {
            if has_ground_column(grid, boss.center_x + 64.0) {
                boss.center_x + 64.0
            } else {
                boss.center_x - 16.0
            }
        }
        2 => boss.center_x - 32.0,
        _ => {
            if has_ground_column(grid, boss.center_x + 32.0) {
                boss.center_x + 32.0
            } else {
                boss.center_x - 16.0
            }
        }
    };
    let target_col = ((target_x + TILE * 0.5) / TILE).floor() as i32;
    boss.action_queue.push_back(DolfAction::Move {
        target_col,
        duration: 3.0,
    });
}

pub(super) fn on_revived(boss: &mut DolfBoss, grid: &TerrainGrid) {
    boss.revive_count += 1;
    boss.action_queue.clear();
    boss.action_queue.push_back(DolfAction::Wait(1.0));
    let shifted = (boss.feet.x / TILE).floor() * TILE + 92.0;
    if shifted > boss.center_x {
        if has_ground_column(grid, shifted) {
            boss.center_x = shifted;
        }
    } else if has_ground_column(grid, boss.center_x + 92.0) {
        boss.center_x += 92.0;
    }
    if boss.revive_count < 3 || boss.revive_count % 2 == 1 {
        boss.want_to_jump_to_safety = true;
    }
    let row = ((boss.feet.y + TILE * 0.5) / TILE).floor() as i32;
    if boss.want_to_jump_to_safety {
        let target_col = ((boss.center_x + TILE * 0.5) / TILE).floor() as i32;
        boss.action_queue.push_back(DolfAction::UseSpecial2 {
            target_col,
            target_row: row + 32,
            duration: 4.0,
        });
    } else {
        boss.action_queue.push_back(DolfAction::UseSpecial3(2.0));
    }
}
