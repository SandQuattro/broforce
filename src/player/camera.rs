//! `Player1Bubble` reaction bubble animation (`update_player_bubble`) and
//! `SortOfFollow` gameplay camera tracking (`follow_camera`).

use bevy::window::PrimaryWindow;

use crate::coop::{
    CoopInputs, CoopLeashConfig, CoopRoster, MAX_LOCAL_PLAYERS, OffscreenAction, PlayerSlot,
    coop_camera_focus, step_offscreen_leash,
};
use crate::cutscene::CutsceneState;
use crate::extraction::{ExtractionState, FlightView};
use crate::input::PlayerInput;
use crate::mouth_pipes::InPipe;
use crate::parallax::{ParallaxCamera, VIEW_HALF_WIDTH};
use crate::terrain::TerrainGrid;
use crate::vfx::CameraShake;

use super::parachute::Parachute;
use super::*;

/// `ReactionBubble.Update` of `Player1Bubble` (and co-op P2..P4 bubbles), and
/// the `idleTime` of each hero.
#[allow(clippy::too_many_arguments)]
pub fn update_player_bubble(
    time: Res<Time>,
    cutscene: Option<Res<CutsceneState>>,
    fail: Option<Res<crate::flow::MissionFail>>,
    net: Option<Res<crate::net::NetSession>>,
    input: Res<PlayerInput>,
    coop_inputs: Option<Res<CoopInputs<PlayerInput>>>,
    lives: Query<(Option<&PlayerSlot>, &PlayerLife)>,
    mut was_dead: Local<[bool; MAX_LOCAL_PLAYERS]>,
    mut bubbles: Query<(
        Option<&PlayerSlot>,
        &mut PlayerBubble,
        &mut Sprite,
        &mut Visibility,
    )>,
) {
    if cutscene.is_some_and(|c| c.active) || fail.is_some_and(|f| f.active) {
        return;
    }
    const FRAME: f32 = 0.0334;
    const REST_TIME: f32 = 4.0;
    const LONELY: f32 = 10.0;
    let t = time.delta_secs().min(0.033);
    let mut dead_by_slot = [false; MAX_LOCAL_PLAYERS];
    for (slot, life) in &lives {
        dead_by_slot[slot.copied().unwrap_or(PlayerSlot::P1).index()] = life.dead;
    }
    let mut revived_by_slot = [false; MAX_LOCAL_PLAYERS];
    for idx in 0..MAX_LOCAL_PLAYERS {
        revived_by_slot[idx] =
            std::mem::replace(&mut was_dead[idx], dead_by_slot[idx]) && !dead_by_slot[idx];
    }
    for (slot, mut bubble, mut look, mut vis) in &mut bubbles {
        let slot = slot.copied().unwrap_or(PlayerSlot::P1);
        let idx = slot.index();
        let inp = if let Some(ns) = net.as_deref().filter(|n| n.is_client()) {
            if slot.0 == ns.local_slot {
                *input
            } else {
                PlayerInput::default()
            }
        } else {
            coop_inputs.as_deref().map_or_else(
                || {
                    if idx == 0 {
                        *input
                    } else {
                        PlayerInput::default()
                    }
                },
                |c| *c.get(slot.0),
            )
        };
        let dead = dead_by_slot[idx];
        let next_hero = revived_by_slot[idx];
        let busy = inp.move_x != 0.0
            || inp.move_y != 0.0
            || inp.jump_held
            || inp.fire_held
            || inp.special_held
            || inp.melee_held;
        bubble.flash -= t;
        bubble.idle = if dead || busy { 0.0 } else { bubble.idle + t };
        let gone = bubble.frame >= PlayerBubble::GONE;
        if dead {
            bubble.leave();
        } else if next_hero || (gone && bubble.idle >= LONELY) {
            bubble.show();
        }
        if bubble.frame < PlayerBubble::GONE {
            bubble.counter += t;
            if bubble.counter > FRAME {
                bubble.counter -= FRAME;
                bubble.frame += 1;
                if bubble.frame == PlayerBubble::REST {
                    bubble.counter -= REST_TIME;
                }
            }
        }
        if bubble.frame < PlayerBubble::GONE {
            look.rect = Some(bubble.picture());
            vis.set_if_neq(Visibility::Inherited);
        } else {
            vis.set_if_neq(Visibility::Hidden);
        }
    }
}

/// `ClampPosition` of a camera that follows a helicopter, and the speed of `PanUpward`.
const FLIGHT_VIEW: Vec2 = Vec2::new(8000.0, 10000.0);
const RISING_VIEW: f32 = 60.0;

/// Camera follow matching the original view bounds (`SortOfFollow` subset):
/// horizontal lead/clamp at the 454-unit width and vertical clamp within the
/// level height so the camera never shows empty void beyond map edges. The zoom
/// scales the camera entity, which keeps its children (HUD, cards) as they are.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn follow_camera(
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    triggers: Option<Res<crate::triggers::TriggerRuntime>>,
    extraction: Option<Res<ExtractionState>>,
    versus: Option<Res<crate::versus::VersusState>>,
    mut shake: Option<ResMut<CameraShake>>,
    mut roster: Option<ResMut<CoopRoster>>,
    (active_bro, coop_art): (Option<Res<ActiveBroDef>>, Option<Res<crate::coop::CoopArt>>),
    (buffs, coop_buffs): (Option<Res<ActiveSpecialBuffs>>, Option<Res<CoopBuffs>>),
    windows: Query<&Window, With<PrimaryWindow>>,
    mut player_q: Query<
        (
            Option<&PlayerSlot>,
            &mut Transform,
            Option<&PlayerIntro>,
            Option<&mut PlayerLife>,
            &mut Parachute,
            Has<InPipe>,
            &mut Player,
        ),
        (
            With<Player>,
            Without<ParallaxCamera>,
            Without<RemoteRocketState>,
        ),
    >,
    remote_q: Query<
        &Transform,
        (
            With<RemoteRocketState>,
            Without<ParallaxCamera>,
            Without<Player>,
        ),
    >,
    mut cam_q: Query<&mut Transform, With<ParallaxCamera>>,
    mut followed: Local<Vec2>,
) {
    let Ok(mut cam) = cam_q.single_mut() else {
        return;
    };
    let zoom = triggers.as_deref().map_or(1.0, |tr| tr.view.size);
    cam.scale = Vec3::new(zoom, zoom, 1.0);
    // Optional static camera override for visual parity captures: BF_CAM="x,y".
    if let Ok(spec) = std::env::var("BF_CAM")
        && let Some((x, y)) = spec.split_once(',')
        && let (Ok(x), Ok(y)) = (x.trim().parse::<f32>(), y.trim().parse::<f32>())
    {
        cam.translation.x = x;
        cam.translation.y = y;
        return;
    }
    let mut positions: Vec<(Vec2, bool)> = Vec::new();
    for (slot, player_tf, intro, life, chute, is_in_pipe, _) in player_q.iter() {
        if intro.is_some_and(|i| i.pending) && !is_in_pipe {
            continue;
        }
        let slot_idx = slot.copied().unwrap_or(PlayerSlot::P1).0;
        let mut raw = player_tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
        raw.y = chute.view(raw.y);
        let slot_bro_id = if slot_idx == 0 {
            active_bro.as_deref().map(|a| a.0.id)
        } else {
            coop_art
                .as_deref()
                .and_then(|a| a.def(slot_idx))
                .map(|d| d.id)
        };
        if slot_bro_id == Some(38)
            && let Some(p1) = buffs.as_deref()
        {
            let b = CoopBuffs::get(slot_idx, p1, coop_buffs.as_deref());
            raw = bros::seth_brondle::camera_follow_pos(b, raw);
        }
        positions.push((raw, life.is_some_and(|l| l.dead)));
    }
    // The camera stays with the dead ones when nobody is left.
    let is_over = positions.iter().all(|(_, is_dead)| *is_dead);
    let followed_heroes: Vec<Vec2> = (positions.into_iter())
        .filter(|(_, is_dead)| is_over || !is_dead)
        .map(|(at, _)| at)
        .collect();
    let Some(hero_focus) = coop_camera_focus(followed_heroes.iter().copied(), Some(100.0)) else {
        return;
    };
    let aspect = windows
        .single()
        .map(|w| w.width() / w.height().max(1.0))
        .unwrap_or(16.0 / 9.0);
    let half_width = VIEW_HALF_WIDTH * zoom;
    let half_height = half_width / aspect.max(0.1);
    let world = grid.world_size();
    // Original HeroController.GetGetFollowPosition + SortOfFollow.LateUpdate:
    // followPos tracks active RemoteRocket (`AddTemporaryPlayerTarget: true`),
    // scripted `CameraMove` triggers, or otherwise the alive heroes' midpoint.
    let scripted = triggers.as_deref().and_then(|tr| tr.camera_target());
    let boss = triggers.as_deref().and_then(|tr| tr.boss_view);
    let wreck = extraction.as_deref().and_then(|end| end.wreck);
    let flight = extraction.as_deref().and_then(|end| end.view);
    let carried = match flight {
        Some(FlightView::Follows(at)) => Some(at),
        _ => None,
    };
    let is_race = versus
        .as_deref()
        .is_some_and(|v| v.kind == crate::versus::VersusKind::Race);
    let race_focus = if is_race {
        // `SortOfFollow.GetRaceOffset()` (`+worldScreenWidth * 0.1`) +
        // `SortOfFollow.Start()` (`centerY = 170f` for `GameMode.Race` Horizontal).
        Vec2::new(hero_focus.x + half_width * 0.2, 170.0)
    } else {
        hero_focus
    };
    let feet = scripted
        .or(boss)
        .or(wreck)
        .or(carried)
        .or_else(|| remote_q.iter().next().map(|tf| tf.translation.truncate()))
        .unwrap_or(race_focus);
    let min_x = grid.left_edge() + half_width;
    // `GameModeController.IsHelicopterVictory`.
    let (max_x, max_y) = if carried.is_some() {
        FLIGHT_VIEW.into()
    } else {
        (
            (world.x - half_width).max(min_x),
            (world.y - half_height).max(half_height),
        )
    };
    let target = Vec2::new(feet.x.clamp(min_x, max_x), feet.y.clamp(half_height, max_y));
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    let prev_shake = shake
        .as_deref()
        .map(|s| s.last_offset)
        .unwrap_or(Vec2::ZERO);
    // `SortOfFollow.LateUpdate`: a script moves the camera directly, the hero
    // drags it, and after a script it glides back within a second.
    let way_back = triggers.as_deref().and_then(|tr| tr.view.way_back());
    if way_back.is_none() {
        *followed = cam.translation.truncate() - prev_shake;
    }
    *followed = if flight == Some(FlightView::Rises) {
        *followed + Vec2::Y * RISING_VIEW * dt
    } else if scripted.is_some() {
        target
    } else if boss.is_some() {
        followed.lerp(target, dt * 0.5)
    } else if wreck.is_some() {
        followed.lerp(target, dt * 7.0)
    } else {
        followed.lerp(target, (dt * 10.0).min(1.0))
    };
    let lock_x = triggers.as_deref().and_then(|tr| tr.view.lock_x);
    if let (Some(x), None, None) = (lock_x, scripted, boss) {
        followed.x = x.clamp(min_x, max_x);
    }
    let lock_y = triggers.as_deref().and_then(|tr| tr.view.lock_y);
    if let (Some(y), None, None) = (lock_y, scripted, boss) {
        followed.y = y.clamp(half_height, max_y);
    }
    let next_base = way_back.map_or(*followed, |(from, done)| from.lerp(*followed, done));
    let next_shake = shake
        .as_deref_mut()
        .map(|s| s.step(dt))
        .unwrap_or(Vec2::ZERO);
    cam.translation.x = next_base.x + next_shake.x;
    cam.translation.y = next_base.y + next_shake.y;

    // Co-op offscreen leash: if 2+ players are alive and one drifts outside the
    // camera view for longer than the grace window, parachute them to the lead bro.
    // Disabled in Versus/Race (`RaceModeController` crushes trailing players instead)
    // and while the camera shows something else than the lead bro.
    let in_versus = versus.as_deref().is_some_and(|v| v.is_active());
    let cfg = CoopLeashConfig::default();
    let view_half = Vec2::new(half_width, half_height);
    if !in_versus
        && !is_over
        && followed_heroes.len() >= 2
        && let Some(roster) = roster.as_deref_mut()
        && let Some(lead_pos) = followed_heroes
            .iter()
            .copied()
            .max_by(|a, b| a.x.total_cmp(&b.x))
        && (lead_pos - next_base)
            .abs()
            .cmple(view_half + cfg.margin)
            .all()
    {
        for (slot, mut tf, intro, mut life, mut chute, _, mut player) in &mut player_q {
            if intro.is_some_and(|i| i.pending) || life.as_deref().is_some_and(|l| l.dead) {
                continue;
            }
            let idx = slot.copied().unwrap_or(PlayerSlot::P1).index();
            let pos = tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
            if let OffscreenAction::PullTo(anchor) = step_offscreen_leash(
                pos,
                lead_pos + Vec2::new(0.0, 24.0),
                next_base,
                view_half,
                &cfg,
                &mut roster.slots[idx].offscreen_secs,
                dt,
            ) {
                tf.translation.x = anchor.x;
                tf.translation.y = anchor.y + SPRITE_OFFSET_Y;
                player.vel = Vec2::ZERO;
                player.grounded = false;
                player.on_ladder = false;
                player.wall_dir = 0;
                chute.call();
                if let Some(l) = life.as_deref_mut() {
                    l.invuln = l.invuln.max(1.0);
                }
            }
        }
    }
}
