//! Suicide Horde (`GameMode.SuicideHorde`, `GameModeController.cs` + `MookDoor.cs`).
//!
//! Pits 1–4 players on an arena against escalating waves of suicide bombers
//! (`MookKind::Suicide`, plus `MookKind::SuicideBig` from wave 3 and
//! `MookKind::UndeadBomber` from wave 5), awarding special-ammo refills between
//! waves and tracking wave/kill records.

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::cutscene::CutsceneState;
use crate::doodads::{DoodadSprites, Mook, MookKind, spawn_mook_entity};
use crate::flow::MissionFail;
use crate::level::LevelData;
use crate::menu::GameScreen;
use crate::parallax::TILE;
use crate::player::{Player, PlayerIntro, PlayerLife};
use crate::terrain::TerrainGrid;
use crate::vfx::{VfxEvent, emit_vfx};

use super::ExtraModeState;

const WAVE_BREAK_SECS: f32 = 2.4;

fn wave_size(wave: u32) -> u32 {
    5 + wave * 3
}

fn spawn_interval_for_wave(wave: u32) -> f32 {
    (0.85 - (wave.saturating_sub(1) as f32) * 0.07).clamp(0.28, 0.85)
}

fn pick_bomber_kind(wave: u32, roll: f32) -> MookKind {
    if wave >= 5 && roll < 0.22 {
        MookKind::UndeadBomber
    } else if wave >= 3 && roll < 0.40 {
        MookKind::SuicideBig
    } else {
        MookKind::Suicide
    }
}

/// Finds a safe open air/ground spawn position on the arena edges for a wave bomber.
fn pick_spawn_feet(grid: &TerrainGrid, level: &LevelData, roll: f32, side_right: bool) -> Vec2 {
    let min_col = (level.first_col + 2).min(grid.width.saturating_sub(2));
    let max_col = grid.width.saturating_sub(3).max(min_col);
    let col = if side_right {
        max_col.saturating_sub((roll * 4.0) as usize)
    } else {
        (min_col + (roll * 4.0) as usize).min(max_col)
    };
    // Scan top-down for the highest open cell above a solid block.
    for row in (2..grid.height.saturating_sub(2)).rev() {
        let solid_below = grid.raw(col as i32, (row - 1) as i32) != 0;
        let open_here = grid.raw(col as i32, row as i32) == 0;
        let open_above = grid.raw(col as i32, (row + 1) as i32) == 0;
        if solid_below && open_here && open_above {
            return Vec2::new(col as f32 * TILE, row as f32 * TILE - TILE * 0.5);
        }
    }
    let fallback_row = (grid.height / 2).max(2) as f32;
    Vec2::new(col as f32 * TILE, fallback_row * TILE)
}

/// Drives escalating Suicide Horde waves, kill tracking, between-wave refills,
/// and Horde Game Over retry/menu flow.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_suicide_horde(
    mut commands: Commands,
    time: Res<Time>,
    keys: Option<Res<ButtonInput<KeyCode>>>,
    mut extra: ResMut<ExtraModeState>,
    (cutscene, mut fail, mut screen, level, grid, doodads): (
        Option<Res<CutsceneState>>,
        ResMut<MissionFail>,
        ResMut<GameScreen>,
        Option<Res<LevelData>>,
        Option<Res<TerrainGrid>>,
        Option<Res<DoodadSprites>>,
    ),
    (mut sfx, mut vfx): (
        Option<ResMut<Messages<Sfx>>>,
        Option<ResMut<Messages<VfxEvent>>>,
    ),
    mut players: Query<(&mut Player, Option<&PlayerIntro>, Option<&PlayerLife>)>,
    mooks: Query<&Mook>,
) {
    if !extra.is_suicide_horde() {
        return;
    }
    if cutscene.as_deref().is_some_and(|c| c.active) {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.0334);

    // Handle Game Over input (Enter = retry arena, Esc = Extra Modes menu).
    if extra.horde_over {
        fail.active = false;
        extra.horde_over_timer += dt;
        if extra.horde_over_timer >= 0.6
            && let Some(k) = keys.as_deref()
        {
            if k.just_pressed(KeyCode::Enter)
                || k.just_pressed(KeyCode::Space)
                || k.just_pressed(KeyCode::KeyZ)
            {
                extra.reset_level_runtime();
                fail.active = false;
                fail.restart = true;
            } else if k.just_pressed(KeyCode::Escape) {
                extra.stop();
                fail.active = false;
                *screen = GameScreen::ExtraModes;
            }
        }
        return;
    }

    let any_intro = players
        .iter()
        .any(|(_, intro, _)| intro.is_some_and(|i| i.pending));
    if any_intro {
        return;
    }

    // Check if all players have fallen (`GameModeController.cs:405`).
    let total_players = players.iter().count();
    let alive_players = players
        .iter()
        .filter(|(_, _, life)| !life.is_some_and(|l| l.dead))
        .count();
    if total_players > 0 && alive_players == 0 {
        extra.horde_over = true;
        extra.horde_over_timer = 0.0;
        extra.best_wave = extra.best_wave.max(extra.wave);
        fail.active = false; // Suicide Horde shows its own wave summary instead of standard fail!
        emit_sfx(&mut sfx, Sfx::AnnouncerMissionFailed);
        return;
    }

    extra.horde_time += dt;

    // Track bomber kills since last frame.
    let alive_mooks = mooks.iter().filter(|m| m.alive).count();
    if alive_mooks < extra.prev_alive_mooks {
        extra.horde_kills += (extra.prev_alive_mooks - alive_mooks) as u32;
    }
    extra.prev_alive_mooks = alive_mooks;

    // Between waves countdown.
    if extra.wave_to_spawn == 0 && alive_mooks == 0 {
        if extra.between_waves_timer <= 0.0 {
            extra.wave += 1;
            extra.best_wave = extra.best_wave.max(extra.wave);
            extra.wave_to_spawn = wave_size(extra.wave);
            extra.spawn_timer = 0.1;
            emit_sfx(
                &mut sfx,
                if extra.wave == 1 {
                    Sfx::AnnouncerGo
                } else {
                    Sfx::Cheer
                },
            );
            // Reward surviving players with +2 special ammo at the start of waves 2+.
            if extra.wave > 1 {
                for (mut player, _, life) in &mut players {
                    if !life.is_some_and(|l| l.dead) {
                        player.special_ammo = player.special_ammo.saturating_add(2).min(9);
                    }
                }
                emit_sfx(&mut sfx, Sfx::AmmoTaken);
            }
        } else {
            extra.between_waves_timer = (extra.between_waves_timer - dt).max(0.0);
        }
        return;
    }

    // Spawn queued bombers for the active wave.
    if extra.wave_to_spawn > 0 {
        extra.spawn_timer -= dt;
        if extra.spawn_timer <= 0.0
            && let (Some(g), Some(lvl), Some(sp)) =
                (grid.as_deref(), level.as_deref(), doodads.as_deref())
        {
            extra.spawn_timer = spawn_interval_for_wave(extra.wave);
            extra.wave_to_spawn -= 1;
            let side_right = extra.wave_to_spawn.is_multiple_of(2);
            let pos_roll = extra.next_rand();
            let kind_roll = extra.next_rand();
            let feet = pick_spawn_feet(g, lvl, pos_roll, side_right);
            let kind = pick_bomber_kind(extra.wave, kind_roll);
            let parachute = kind_roll > 0.72;
            let spawn_pos = if parachute {
                feet + Vec2::Y * 48.0
            } else {
                feet
            };
            spawn_mook_entity(&mut commands, sp, spawn_pos, kind, parachute, true);
            extra.prev_alive_mooks += 1;
            emit_vfx(&mut vfx, VfxEvent::AlertBubble { pos: spawn_pos });
            emit_sfx(&mut sfx, Sfx::BomberCharge);
            if extra.wave_to_spawn == 0 {
                extra.between_waves_timer = WAVE_BREAK_SECS;
            }
        }
    }
}
