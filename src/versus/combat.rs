//! Versus combat systems: projectile/strike ownership tagging, PvP friendly-fire
//! kills & suicide scoring, top-down sudden-death arena collapse
//! (`CollapsingDeathmatchLevel.cs` + `Map.CollapseTop()`), and round-end
//! detection (`GameModeController.cs:411-428, 765-865`).

use bevy::prelude::*;

use crate::audio::{Sfx, Voices, emit_sfx, emit_voice};
use crate::coop::{CoopRoster, MAX_LOCAL_PLAYERS, PlayerSlot};
use crate::cutscene::CutsceneState;
use crate::extraction::ExtractionState;
use crate::flow::MissionFail;
use crate::level::LevelData;
use crate::parallax::{ParallaxCamera, TILE, VIEW_HALF_WIDTH};
use crate::player::bros::StrikeBox;
use crate::player::{Bullet, Explosion, Grenade, Player, PlayerIntro, PlayerLife, SPRITE_OFFSET_Y};
use crate::terrain::{TerrainDirty, TerrainGrid};
use crate::vfx::{BlockDebrisKind, VfxEvent, emit_vfx};

use super::{DEFAULT_COLLAPSE_INTERVAL, MIN_COLLAPSE_ROW, RoundOutcome, VersusKind, VersusState};

/// Player slot (`0..4`) that spawned a [`Bullet`], [`Grenade`], or [`StrikeBox`].
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct AttackOwner(pub u8);

/// Tags newly spawned player projectiles, grenades, and melee strikes with the
/// closest alive player slot so PvP friendly-fire in Deathmatch/BroDown knows
/// who fired the attack without duplicating ownership plumbing across all 48 bros.
#[allow(clippy::type_complexity)]
pub fn tag_attack_owners(
    mut commands: Commands,
    versus: Res<VersusState>,
    players: Query<(Option<&PlayerSlot>, &Transform, Option<&PlayerLife>), With<Player>>,
    bullets: Query<(Entity, &Transform), (With<Bullet>, Without<AttackOwner>)>,
    strikes: Query<(Entity, &Transform), (With<StrikeBox>, Without<AttackOwner>)>,
    grenades: Query<(Entity, &Transform), (With<Grenade>, Without<AttackOwner>)>,
) {
    if !versus.is_pvp_friendly_fire() {
        return;
    }
    let alive: Vec<(u8, Vec2)> = players
        .iter()
        .filter(|(_, _, life)| !life.is_some_and(|l| l.dead))
        .map(|(s, tf, _)| {
            (
                s.copied().unwrap_or(PlayerSlot::P1).0,
                tf.translation.truncate(),
            )
        })
        .collect();
    if alive.is_empty() {
        return;
    }
    let nearest = |pos: Vec2| -> u8 {
        alive
            .iter()
            .min_by(|a, b| {
                a.1.distance_squared(pos)
                    .total_cmp(&b.1.distance_squared(pos))
            })
            .map_or(0, |x| x.0)
    };
    for (e, tf) in &bullets {
        commands
            .entity(e)
            .insert(AttackOwner(nearest(tf.translation.truncate())));
    }
    for (e, tf) in &strikes {
        commands
            .entity(e)
            .insert(AttackOwner(nearest(tf.translation.truncate())));
    }
    for (e, tf) in &grenades {
        commands
            .entity(e)
            .insert(AttackOwner(nearest(tf.translation.truncate())));
    }
}

/// Applies PvP friendly-fire damage in Deathmatch & BroDown:
/// - Enemy player `Bullet`s, `StrikeBox`es, and `Explosion`s kill opposing players
///   (ignoring invulnerable / dead / intro-pending targets).
/// - Credits `versus.kills[attacker]` on PvP kills and `versus.suicides[victim]`
///   on self-inflicted / environmental deaths.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn resolve_versus_pvp_hits(
    mut commands: Commands,
    mut versus: ResMut<VersusState>,
    cutscene: Option<Res<CutsceneState>>,
    mut explosions: MessageReader<Explosion>,
    (mut sfx, mut voices): (Option<ResMut<Messages<Sfx>>>, Option<ResMut<Voices>>),
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    bullets: Query<(Entity, &Bullet, &AttackOwner, &Transform), Without<Player>>,
    strikes: Query<(&StrikeBox, &AttackOwner, &Transform), Without<Player>>,
    mut players: Query<
        (
            Option<&PlayerSlot>,
            &mut Player,
            &Transform,
            Option<&PlayerIntro>,
            Option<&mut PlayerLife>,
        ),
        With<Player>,
    >,
) {
    if !versus.is_pvp_friendly_fire() || versus.round_over || cutscene.is_some_and(|c| c.active) {
        explosions.clear();
        return;
    }

    versus.killed_by_opponent = [false; MAX_LOCAL_PLAYERS];
    let booms: Vec<Explosion> = explosions.read().copied().collect();
    let mut despawn_bullets: Vec<Entity> = Vec::new();
    let mut kill_events: Vec<(u8, Option<u8>, Vec2)> = Vec::new();

    for (slot_opt, mut player, tf, intro, mut life_opt) in &mut players {
        let victim = slot_opt.copied().unwrap_or(PlayerSlot::P1).0;
        let Some(life) = life_opt.as_deref_mut() else {
            continue;
        };
        if intro.is_some_and(|i| i.pending) || life.dead || life.invuln > 0.0 {
            continue;
        }
        let feet = tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
        let center = feet + Vec2::new(0.0, 9.5);
        let half = Vec2::new(6.0, 10.0);

        let mut killer: Option<u8> = None;
        let mut hit = false;

        // 1. Opposing player bullets.
        for (be, bullet, owner, btf) in &bullets {
            if owner.0 == victim || despawn_bullets.contains(&be) {
                continue;
            }
            let bp = btf.translation.truncate();
            let rad = (bullet.def.size * 0.5).max(4.0);
            if (bp.x - center.x).abs() <= half.x + rad && (bp.y - center.y).abs() <= half.y + rad {
                killer = Some(owner.0);
                hit = true;
                despawn_bullets.push(be);
                player.vel.x = bullet.vel.x.signum() * 140.0;
                player.vel.y = 110.0;
                break;
            }
        }

        // 2. Opposing player melee / special strikes.
        if !hit {
            for (strike, owner, stf) in &strikes {
                if owner.0 == victim {
                    continue;
                }
                let sp = stf.translation.truncate();
                if (sp.x - center.x).abs() <= half.x + strike.half.x
                    && (sp.y - center.y).abs() <= half.y + strike.half.y
                {
                    killer = Some(owner.0);
                    hit = true;
                    player.vel = strike.force;
                    break;
                }
            }
        }

        // 3. Player explosions (kills within kill radius; self-blast counts as suicide).
        if !hit {
            for boom in &booms {
                let kill_r = boom.units.kill.max(boom.radius * 0.65);
                if kill_r > 0.0 && center.distance(boom.pos) <= kill_r {
                    hit = true;
                    // Attribute explosion kill to nearest living opponent if any, else suicide.
                    killer = None;
                    let away = (center - boom.pos).normalize_or_zero();
                    player.vel = away * 180.0 + Vec2::Y * 140.0;
                    break;
                }
            }
        }

        if hit {
            life.dead = true;
            life.timer = 1.6;
            life.hit_applied = false;
            kill_events.push((victim, killer, center));
        }
    }

    for be in despawn_bullets {
        commands.entity(be).try_despawn();
    }

    for (victim, killer, pos) in kill_events {
        if let Some(k) = killer
            && k != victim
        {
            versus.kills[k as usize] += 1;
            versus.killed_by_opponent[victim as usize] = true;
        } else {
            versus.suicides[victim as usize] += 1;
        }
        emit_voice(&mut sfx, &mut voices, PlayerSlot(victim), Sfx::Hurt);
        emit_vfx(
            &mut vfx,
            VfxEvent::BloodBurst {
                pos,
                count: 10,
                big: true,
            },
        );
    }
}

/// `CollapsingDeathmatchLevel.cs` + `Map.CollapseTop()` (`Map.cs:8326-8355`):
/// Periodically collapses 3 rows from the top of the arena (`0.2 s` per row)
/// down to row `MIN_COLLAPSE_ROW` (11), preserving barrels, crates, and ladders
/// so combat steadily concentrates into the lower pit.
#[allow(clippy::too_many_arguments)]
pub fn update_versus_collapse(
    time: Res<Time>,
    mut versus: ResMut<VersusState>,
    roster: Option<Res<CoopRoster>>,
    mut grid: ResMut<TerrainGrid>,
    mut dirty: ResMut<TerrainDirty>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
) {
    if !versus.uses_collapse() || versus.round_over {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    let total_lives: i32 = roster.as_deref().map_or(0, |r| {
        (0..MAX_LOCAL_PLAYERS)
            .filter(|&i| versus.participants[i] && r.is_joined(i as u8))
            .map(|i| r.lives(i as u8))
            .sum()
    });

    let c = &mut versus.collapse;
    c.elapsed += dt;
    if !c.initialized {
        c.initialized = true;
        c.highest_solid_row = (0..grid.height)
            .rev()
            .find(|&row| (0..grid.width).any(|col| grid.is_solid(col as i32, row as i32)))
            .unwrap_or(MIN_COLLAPSE_ROW);
        c.last_fall_time = c.elapsed;
        c.tracked_lives = total_lives;
        return;
    }

    if c.collapsing {
        c.collapse_timer += dt;
        if c.collapse_timer >= 0.2 {
            c.collapse_timer -= 0.2;
            collapse_top_row(
                &mut grid,
                &mut c.highest_solid_row,
                &mut dirty,
                &mut sfx,
                &mut vfx,
            );
            c.rows_remaining = c.rows_remaining.saturating_sub(1);
            if c.rows_remaining == 0 {
                c.collapsing = false;
            }
        }
        return;
    }

    let since_last = c.elapsed - c.last_fall_time;
    let fast_trigger =
        total_lives < c.tracked_lives - 2 && since_last > DEFAULT_COLLAPSE_INTERVAL / 3.0;
    if since_last >= DEFAULT_COLLAPSE_INTERVAL || fast_trigger {
        c.last_fall_time = c.elapsed;
        c.tracked_lives = total_lives;
        c.collapsing = true;
        c.collapse_timer = 0.0;
        c.rows_remaining = 3;
    }
}

/// `Map.CollapseTop()` (`Map.cs:8326-8355`): crumbles one row at
/// `highest_solid_row`, preserving barrels, crates, ladders, and tyres.
pub fn collapse_top_row(
    grid: &mut TerrainGrid,
    highest_solid_row: &mut usize,
    dirty: &mut TerrainDirty,
    sfx: &mut Option<ResMut<Messages<Sfx>>>,
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
) -> usize {
    if *highest_solid_row <= MIN_COLLAPSE_ROW {
        return 0;
    }
    *highest_solid_row = highest_solid_row.saturating_sub(1).max(MIN_COLLAPSE_ROW);
    let target_row = (*highest_solid_row + 1).min(grid.height.saturating_sub(1));
    let mut cleared = 0usize;
    for col in 0..grid.width {
        let raw = grid.cells[target_row][col];
        // Skip empty, ladders, barrels, crates, and tyres (`Map.cs:8344`).
        if raw == 0
            || !grid.is_solid(col as i32, target_row as i32)
            || grid.is_ladder(col as i32, target_row as i32)
            || crate::terrain::is_loose(raw)
        {
            continue;
        }
        grid.cells[target_row][col] = 0;
        cleared += 1;
        if cleared <= 6 {
            let pos = Vec2::new(col as f32 * TILE, target_row as f32 * TILE);
            emit_vfx(
                vfx,
                VfxEvent::BlockDestroyed {
                    pos,
                    kind: BlockDebrisKind::Dirt,
                    blast_origin: pos,
                },
            );
        }
    }
    if cleared > 0 {
        dirty.0 = true;
        emit_sfx(sfx, Sfx::TileBreakStone);
    }
    cleared
}

/// Picks the arena [`LevelData::spawn_points`] location farthest from all living
/// opposing players so respawning bros don't spawn-camp or overlap.
pub fn farthest_spawn_point(spawns: &[Vec2], living_others: &[Vec2]) -> Vec2 {
    if spawns.is_empty() {
        return Vec2::ZERO;
    }
    if living_others.is_empty() {
        return spawns[0];
    }
    spawns
        .iter()
        .copied()
        .max_by(|a, b| {
            let da = living_others
                .iter()
                .map(|o| a.distance_squared(*o))
                .fold(f32::INFINITY, f32::min);
            let db = living_others
                .iter()
                .map(|o| b.distance_squared(*o))
                .fold(f32::INFINITY, f32::min);
            da.total_cmp(&db)
        })
        .unwrap_or(spawns[0])
}

/// Manages Versus respawn positions, uncredited suicide tracking, Race
/// trailing-edge crush (`RaceModeController.cs`), Race helicopter finish, and
/// Last-Bro-Standing round completion (`GameModeController.cs:411-448, 765-1155`).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_versus_round(
    time: Res<Time>,
    level: Option<Res<LevelData>>,
    roster: Option<Res<CoopRoster>>,
    extraction: Option<Res<ExtractionState>>,
    mut versus: ResMut<VersusState>,
    mut fail: ResMut<MissionFail>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    cam_q: Query<&Transform, With<ParallaxCamera>>,
    mut players: Query<(
        Option<&PlayerSlot>,
        &mut Player,
        &Transform,
        Option<&PlayerIntro>,
        Option<&mut PlayerLife>,
    )>,
) {
    if !versus.is_active() {
        return;
    }
    // Suppress campaign MissionFail overlay in Versus — `ScoreScreen` owns round end.
    if fail.active {
        fail.active = false;
        fail.timer = 0.0;
    }

    let dt = time.delta_secs().clamp(0.0, 0.0334);
    if versus.round_over {
        versus.round_timer += dt;
        return;
    }

    // `RaceModeController.cs`: crush any living player who falls behind the left
    // edge of the scrolling horizontal Race camera (`x < screenMinX`).
    if versus.kind == VersusKind::Race
        && let Ok(cam_tf) = cam_q.single()
    {
        let kill_x = cam_tf.translation.x - VIEW_HALF_WIDTH - 4.0;
        let mut crushed: Vec<Vec2> = Vec::new();
        for (_, mut player, tf, intro, mut life_opt) in &mut players {
            if intro.is_some_and(|i| i.pending) {
                continue;
            }
            let Some(life) = life_opt.as_deref_mut() else {
                continue;
            };
            if life.dead {
                continue;
            }
            let feet = tf.translation.truncate() - Vec2::Y * SPRITE_OFFSET_Y;
            if feet.x < kill_x {
                life.dead = true;
                life.timer = 1.6;
                life.hit_applied = false;
                player.vel = Vec2::new(200.0, 100.0);
                crushed.push(feet + Vec2::new(0.0, 9.5));
            }
        }
        for pos in crushed {
            emit_sfx(&mut sfx, Sfx::Hurt);
            emit_vfx(
                &mut vfx,
                VfxEvent::BloodBurst {
                    pos,
                    count: 10,
                    big: true,
                },
            );
        }
    }

    let spawns = level
        .as_deref()
        .map(LevelData::spawn_points)
        .unwrap_or_default();
    let mut alive_positions: Vec<(u8, Vec2)> = Vec::new();
    let mut alive_count = 0usize;
    let mut deployed_count = 0usize;
    let mut last_alive_slot: Option<u8> = None;

    for (slot_opt, _, tf, intro, life) in &players {
        let slot = slot_opt.copied().unwrap_or(PlayerSlot::P1).0;
        if !intro.is_some_and(|i| i.pending) {
            deployed_count += 1;
        }
        let dead = life.is_some_and(|l| l.dead);
        if dead && !versus.prev_dead[slot as usize] && !versus.killed_by_opponent[slot as usize] {
            versus.suicides[slot as usize] += 1;
        }
        versus.prev_dead[slot as usize] = dead;
        if !dead {
            alive_count += 1;
            last_alive_slot = Some(slot);
            alive_positions.push((slot, tf.translation.truncate() - Vec2::Y * SPRITE_OFFSET_Y));
        }
    }

    // Update each dead player's respawn anchor to the arena SpawnPoint farthest
    // from living opponents (Deathmatch & BroDown only).
    if versus.uses_arena_spawns() && !spawns.is_empty() {
        for (slot_opt, mut player, _, _, life) in &mut players {
            if !life.as_deref().is_some_and(|l| l.dead) {
                continue;
            }
            let slot = slot_opt.copied().unwrap_or(PlayerSlot::P1).0;
            let others: Vec<Vec2> = alive_positions
                .iter()
                .filter(|(s, _)| *s != slot)
                .map(|(_, p)| *p)
                .collect();
            player.spawn = farthest_spawn_point(&spawns, &others);
        }
    }

    // `GameMode.Race` helicopter finish (`GameModeController.cs:1100-1155`):
    // 1 player boarded -> wins the Race; 2+ players boarded -> tied BroDown!
    if versus.kind == VersusKind::Race
        && let Some(ext) = extraction.as_deref()
        && ext.is_over()
    {
        let boarded: Vec<u8> = (0..MAX_LOCAL_PLAYERS)
            .filter(|&i| versus.participants[i] && ext.boarded_slots[i])
            .map(|i| i as u8)
            .collect();
        versus.round_over = true;
        versus.round_timer = 0.0;
        versus.brodown_tied = [false; MAX_LOCAL_PLAYERS];
        match boarded.as_slice() {
            &[win] => {
                versus.winner = Some(win);
                versus.is_draw = false;
                versus.round_wins[win as usize] += 1;
                emit_sfx(&mut sfx, Sfx::AnnouncerCelebration);
            }
            many if many.len() >= 2 => {
                versus.winner = None;
                versus.is_draw = true;
                versus.pre_brodown_kind = VersusKind::Race;
                for &s in many {
                    versus.brodown_tied[s as usize] = true;
                }
                emit_sfx(&mut sfx, Sfx::BassDrop);
            }
            _ => {
                if let Some(win) = last_alive_slot {
                    versus.winner = Some(win);
                    versus.is_draw = false;
                    versus.round_wins[win as usize] += 1;
                    emit_sfx(&mut sfx, Sfx::AnnouncerCelebration);
                } else {
                    versus.winner = None;
                    versus.is_draw = true;
                }
            }
        }
        return;
    }

    // Check Last-Bro-Standing round completion (`GameModeController.cs:413-448`).
    let participant_count = versus.participants.iter().filter(|&&p| p).count();
    if participant_count < 2 {
        return;
    }
    if versus.kind == VersusKind::Race {
        if deployed_count == 0 {
            return;
        }
        if alive_count <= 1 {
            versus.round_over = true;
            versus.round_timer = 0.0;
            versus.brodown_tied = [false; MAX_LOCAL_PLAYERS];
            if let Some(win) = last_alive_slot {
                versus.winner = Some(win);
                versus.is_draw = false;
                versus.round_wins[win as usize] += 1;
                emit_sfx(&mut sfx, Sfx::AnnouncerCelebration);
            } else {
                // Everyone died simultaneously -> `"TIED!"` and replay current course.
                versus.winner = None;
                versus.is_draw = true;
            }
        }
        return;
    }
    let players_with_lives = roster.as_deref().map_or(alive_count, |r| {
        (0..MAX_LOCAL_PLAYERS)
            .filter(|&i| {
                versus.participants[i]
                    && r.is_joined(i as u8)
                    && (r.lives(i as u8) > 0 || alive_positions.iter().any(|(s, _)| *s == i as u8))
            })
            .count()
    });
    if alive_count <= 1 && players_with_lives <= 1 {
        versus.round_over = true;
        versus.round_timer = 0.0;
        match versus.kind {
            VersusKind::BroDown => {
                if let Some(win) = last_alive_slot {
                    versus.winner = Some(win);
                    versus.is_draw = false;
                    versus.round_wins[win as usize] += 1;
                    emit_sfx(&mut sfx, Sfx::AnnouncerCelebration);
                } else {
                    versus.winner = None;
                    versus.is_draw = true;
                }
            }
            VersusKind::Deathmatch => match versus.evaluate_deathmatch_outcome() {
                RoundOutcome::Winner(win) => {
                    versus.winner = Some(win);
                    versus.is_draw = false;
                    versus.round_wins[win as usize] += 1;
                    emit_sfx(&mut sfx, Sfx::AnnouncerCelebration);
                }
                RoundOutcome::Tie(tied) => {
                    versus.winner = None;
                    versus.is_draw = true;
                    versus.pre_brodown_kind = VersusKind::Deathmatch;
                    versus.brodown_tied = [false; MAX_LOCAL_PLAYERS];
                    for s in tied {
                        versus.brodown_tied[s as usize] = true;
                    }
                    emit_sfx(&mut sfx, Sfx::BassDrop);
                }
                RoundOutcome::NoWinner => {
                    versus.winner = None;
                    versus.is_draw = true;
                }
            },
            VersusKind::Race | VersusKind::Off => {}
        }
    }
}
