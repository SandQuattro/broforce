//! Explosion Run (`ExplodingWorld.cs` + `SortOfFollow.cs` forced scroll).
//!
//! Runs a continuous forced horizontal scroll with a trailing wall of explosions
//! at the left edge of the camera (`minX + 16`), carving terrain, igniting
//! ground, panicking enemies, and crushing anyone caught behind the wall.

use bevy::prelude::*;

use crate::audio::{Sfx, SfxAt, emit_sfx_at};
use crate::coop::{CoopRoster, PlayerSlot};
use crate::cutscene::CutsceneState;
use crate::doodads::Mook;
use crate::extraction::ExtractionState;
use crate::flow::MissionFail;
use crate::parallax::{ParallaxCamera, VIEW_HALF_WIDTH};
use crate::player::{
    Explosion, Flee, PanicPulse, Player, PlayerIntro, PlayerLife, SPRITE_OFFSET_Y, UnitBlast,
};
use crate::vfx::{CameraShake, VfxEvent, emit_vfx};

use super::ExtraModeState;

/// `ExplodingWorld.delay = 2.8f`.
pub const EXPLOSION_START_DELAY: f32 = 2.8;
/// `ExplodingWorld.explosionCount = 5` -> `explosionInterval = 1 / 5 = 0.20 s`.
const EXPLOSION_COUNT: usize = 5;
const EXPLOSION_INTERVAL: f32 = 1.0 / EXPLOSION_COUNT as f32;
/// Base horizontal scroll speed (`SortOfFollow` ForcedHorizontal).
const BASE_SCROLL_SPEED: f32 = 58.0;
const VIEW_HALF_HEIGHT: f32 = 132.0;

/// Drives the `ExplodingWorld` forced camera scroll and trailing blast wall.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_explosion_run(
    time: Res<Time>,
    mut extra: ResMut<ExtraModeState>,
    (cutscene, fail, extraction, mut roster): (
        Option<Res<CutsceneState>>,
        Option<Res<MissionFail>>,
        Option<Res<ExtractionState>>,
        Option<ResMut<CoopRoster>>,
    ),
    (mut explosions, mut vfx, mut sfx_at, mut panics, mut shake): (
        Option<ResMut<Messages<Explosion>>>,
        Option<ResMut<Messages<VfxEvent>>>,
        Option<ResMut<Messages<SfxAt>>>,
        Option<ResMut<Messages<PanicPulse>>>,
        Option<ResMut<CameraShake>>,
    ),
    mut cam_q: Query<&mut Transform, (With<ParallaxCamera>, Without<Player>, Without<Mook>)>,
    mut players: Query<
        (
            Option<&PlayerSlot>,
            &Transform,
            Option<&PlayerIntro>,
            Option<&mut PlayerLife>,
        ),
        (With<Player>, Without<ParallaxCamera>, Without<Mook>),
    >,
    mut mooks: Query<(&mut Mook, &Transform), (Without<ParallaxCamera>, Without<Player>)>,
) {
    if !extra.is_explosion_run() {
        return;
    }
    if cutscene.as_deref().is_some_and(|c| c.active)
        || fail.as_deref().is_some_and(|f| f.active)
        || extraction.as_deref().is_some_and(|e| e.is_over())
    {
        return;
    }
    let any_intro = players
        .iter()
        .any(|(_, _, intro, _)| intro.is_some_and(|i| i.pending));
    if any_intro {
        return;
    }

    let dt = time.delta_secs().clamp(0.0, 0.0334);
    let Ok(mut cam_tf) = cam_q.single_mut() else {
        return;
    };

    if !extra.forced_cam_init {
        extra.forced_cam_x = cam_tf.translation.x;
        extra.forced_cam_init = true;
    }

    // Adaptive scroll speed: speeds up slightly on win streaks, eases slightly after fails.
    let fail_m = extra.explosion_run_fail_m();
    let streak_boost = (extra.wins_in_a_row.min(6) as f32) * 4.5;
    let speed = (BASE_SCROLL_SPEED + streak_boost) * (1.0 - 0.18 * fail_m);

    // Advance explosion timer (starts at -2.8 s so players can accelerate out of spawn).
    extra.explosion_counter += dt;
    if extra.explosion_counter > -1.2 {
        extra.forced_cam_x += speed * dt;
        // ForcedHorizontal never scrolls backwards; players pushing ahead can still lead.
        if cam_tf.translation.x < extra.forced_cam_x {
            cam_tf.translation.x = extra.forced_cam_x;
        } else {
            extra.forced_cam_x = cam_tf.translation.x;
        }
    }

    let cam_pos = cam_tf.translation.truncate();
    let min_x = cam_pos.x - VIEW_HALF_WIDTH;
    let min_y = cam_pos.y - VIEW_HALF_HEIGHT;
    let screen_h = VIEW_HALF_HEIGHT * 2.0 + 48.0;

    // `ExplodingWorld.Update()` trailing wall of blasts at `minX + 16`.
    if extra.explosion_counter > EXPLOSION_INTERVAL {
        let jitter = extra.next_rand();
        extra.explosion_counter -= EXPLOSION_INTERVAL * jitter.max(0.25);

        let offset_dir: i32 = if extra.blast_count.is_multiple_of(2) {
            1
        } else {
            -1
        };
        let slot = ((extra.explosion_index % EXPLOSION_COUNT) as i32 + offset_dir)
            .clamp(0, (EXPLOSION_COUNT - 1) as i32) as f32;
        let rand_y = extra.next_rand();
        let blast_x = min_x + 16.0;
        let blast_y = min_y
            + slot * screen_h / EXPLOSION_COUNT as f32
            + rand_y * screen_h / EXPLOSION_COUNT as f32;
        let blast_pos = Vec2::new(blast_x, blast_y);

        // `MapController.DamageGround(45)` + `EffectsController.CreateShaderExplosion(Large)`.
        if let Some(ex) = explosions.as_deref_mut() {
            ex.write(Explosion {
                pos: blast_pos,
                radius: 45.0,
                damage: 12,
                is_fire: true,
                units: UnitBlast::new(45.0, 28.0, 240.0, 140.0),
            });
        }
        emit_vfx(
            &mut vfx,
            VfxEvent::Explosion {
                pos: blast_pos + Vec2::Y * 10.0,
                radius: 45.0,
            },
        );
        emit_sfx_at(&mut sfx_at, Sfx::Explosion, blast_pos);
        if let Some(p) = panics.as_deref_mut() {
            p.write(PanicPulse {
                pos: Vec2::new(min_x + 40.0, cam_pos.y),
                reach: Vec2::new(140.0, screen_h * 0.5),
                flee: Flee::Side(1.0),
                time: 2.0,
                forgets: false,
            });
        }
        if let Some(sh) = shake.as_deref_mut() {
            sh.trauma = sh.trauma.max(0.32);
        }

        extra.explosion_index = extra.explosion_index.wrapping_add(1);
        extra.blast_count = extra.blast_count.wrapping_add(1);
    }

    // Crush anyone trapped behind the trailing blast wall (`minX + 6`).
    let kill_x = min_x + 6.0;
    for (slot_opt, tf, _, life_opt) in &mut players {
        if tf.translation.x < kill_x
            && let Some(mut life) = life_opt
            && !life.dead
        {
            life.dead = true;
            life.timer = 0.0;
            let slot = slot_opt.copied().unwrap_or(PlayerSlot::P1).0;
            if let Some(r) = roster.as_deref_mut() {
                r.set_lives(slot, 0);
            }
            let pos = tf.translation.truncate() - Vec2::Y * SPRITE_OFFSET_Y;
            emit_vfx(&mut vfx, VfxEvent::Explosion { pos, radius: 36.0 });
            emit_sfx_at(&mut sfx_at, Sfx::Explosion, pos);
        }
    }
    for (mut mook, tf) in &mut mooks {
        if mook.alive && tf.translation.x < kill_x {
            mook.alive = false;
            emit_vfx(
                &mut vfx,
                VfxEvent::BloodBurst {
                    pos: tf.translation.truncate(),
                    count: 10,
                    big: true,
                },
            );
        }
    }
}
