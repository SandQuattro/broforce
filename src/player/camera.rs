//! `Player1Bubble` reaction bubble animation (`update_player_bubble`) and
//! `SortOfFollow` gameplay camera tracking (`follow_camera`).

use bevy::window::PrimaryWindow;

use crate::cutscene::CutsceneState;
use crate::extraction::{ExtractionState, FlightView};
use crate::input::PlayerInput;
use crate::mouth_pipes::InPipe;
use crate::parallax::{ParallaxCamera, VIEW_HALF_WIDTH};
use crate::terrain::TerrainGrid;
use crate::vfx::CameraShake;

use super::parachute::Parachute;
use super::*;

/// `ReactionBubble.Update` of `Player1Bubble`, and the `idleTime` of its hero.
pub fn update_player_bubble(
    time: Res<Time>,
    cutscene: Option<Res<CutsceneState>>,
    fail: Option<Res<crate::flow::MissionFail>>,
    input: Res<PlayerInput>,
    lives: Query<&PlayerLife>,
    mut was_dead: Local<bool>,
    mut bubbles: Query<(&mut PlayerBubble, &mut Sprite, &mut Visibility)>,
) {
    if cutscene.is_some_and(|c| c.active) || fail.is_some_and(|f| f.active) {
        return;
    }
    const FRAME: f32 = 0.0334;
    const REST_TIME: f32 = 4.0;
    const LONELY: f32 = 10.0;
    let t = time.delta_secs().min(0.033);
    let dead = lives.single().is_ok_and(|life| life.dead);
    let next_hero = std::mem::replace(&mut *was_dead, dead) && !dead;
    let busy = input.move_x != 0.0
        || input.move_y != 0.0
        || input.jump_held
        || input.fire_held
        || input.special_held
        || input.melee_held;
    for (mut bubble, mut look, mut vis) in &mut bubbles {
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
    mut shake: Option<ResMut<CameraShake>>,
    active_bro: Option<Res<ActiveBroDef>>,
    buffs: Option<Res<ActiveSpecialBuffs>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    player_q: Query<
        (&Transform, Option<&PlayerIntro>, &Parachute, Has<InPipe>),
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
    let Ok((player_tf, intro, chute, is_in_pipe)) = player_q.single() else {
        return;
    };
    if intro.is_some_and(|i| i.pending) && !is_in_pipe {
        return;
    }
    let aspect = windows
        .single()
        .map(|w| w.width() / w.height().max(1.0))
        .unwrap_or(16.0 / 9.0);
    let half_width = VIEW_HALF_WIDTH * zoom;
    let half_height = half_width / aspect.max(0.1);
    let world = grid.world_size();
    // Original HeroController.GetGetFollowPosition + SortOfFollow.LateUpdate:
    // followPos tracks active RemoteRocket (`AddTemporaryPlayerTarget: true`),
    // scripted `CameraMove` triggers, or otherwise the hero's feet position.
    let scripted = triggers.as_deref().and_then(|tr| tr.camera_target());
    let boss = triggers.as_deref().and_then(|tr| tr.boss_view);
    let wreck = extraction.as_deref().and_then(|end| end.wreck);
    let flight = extraction.as_deref().and_then(|end| end.view);
    let carried = match flight {
        Some(FlightView::Follows(at)) => Some(at),
        _ => None,
    };
    let feet = scripted
        .or(boss)
        .or(wreck)
        .or(carried)
        .or_else(|| remote_q.iter().next().map(|tf| tf.translation.truncate()))
        .unwrap_or_else(|| {
            let mut raw = player_tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
            raw.y = chute.view(raw.y);
            if active_bro.as_deref().is_some_and(|a| a.0.id == 38)
                && let Some(b) = buffs.as_deref()
            {
                bros::seth_brondle::camera_follow_pos(b, raw)
            } else {
                raw
            }
        });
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
}
