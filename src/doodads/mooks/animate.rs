//! Body sprite animation, step dust/treads, brute step shake, and parachute canopy
//! follow/detach for [`super::update_mooks`].

use bevy::prelude::*;

use super::ai::{BehaviorDecision, StatusTick};
use super::movement::MoveResult;
use super::{Mook, MookExtra, MookGun, MookParachute};
use crate::audio::{Sfx, emit_sfx};
use crate::beheading::Victim;
use crate::doodads::mook_kinds::MookKind;
use crate::doodads::mook_spawn::MOOK_CANOPY;
use crate::doodads::reflexes::smoking;
use crate::footsteps::{Move, Tread, Walker, emit_tread};
use crate::melter;
use crate::player::Player;
use crate::scout::Led;
use crate::vfx::{VfxEvent, emit_vfx, run_dust};

/// Animation state exported for [`super::weapons::update_weapons`].
pub(super) struct AnimResult {
    pub moving: bool,
    pub airborne: bool,
    pub frame_changed: bool,
    pub raised_hands: bool,
    pub hides_gun: bool,
}

/// Updates transform, body sprite rect, step dust, brute shake, and parachute canopy.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn update_animation(
    dt: f32,
    who: Victim,
    status: StatusTick,
    decision: &BehaviorDecision,
    moved: &MoveResult,
    mook: &mut Mook,
    mut extra: Option<&mut MookExtra>,
    led: Option<&Led>,
    tf: &mut Transform,
    sprite: &mut Sprite,
    commands: &mut Commands,
    para_q: &mut Query<
        (Entity, &MookParachute, &mut Transform),
        (
            Without<Mook>,
            Without<MookGun>,
            Without<Player>,
            Without<crate::player::HologramDecoy>,
            Without<crate::player::TurkeyLure>,
        ),
    >,
    treads: &mut Option<ResMut<Messages<Tread>>>,
    sfx: &mut Option<ResMut<Messages<Sfx>>>,
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
) -> AnimResult {
    let StatusTick {
        burning,
        panicking,
        dancing,
        is_blind,
        ..
    } = status;
    let kind = decision.kind;
    let pos = moved.pos;
    let dir = moved.dir;
    let has_screamed = (extra.as_deref()).is_some_and(|ex| ex.mind.has_screamed());

    let (frame_w, frame_h, offset_y) = kind.frame_dims();
    let spiral_offset = extra
        .as_deref()
        .map_or(Vec2::ZERO, |ex| ex.jetpack_spiral.offset);
    let spiral_cell = extra
        .as_deref()
        .and_then(|ex| ex.jetpack_spiral.spiral_cell(mook.vel));
    if spiral_cell.is_some() && mook.vel.x.abs() > 1.0 {
        mook.facing = mook.vel.x.signum();
    }
    tf.translation.x = pos.x + spiral_offset.x;
    tf.translation.y = pos.y + offset_y + spiral_offset.y;
    sprite.flip_x = mook.facing < 0.0;

    // Animation: idle col 0 / row 0, run row, airborne flailing row 2 when
    // falling, and raised hands in a panic, also under a parachute
    // (`Mook.AnimateJumping`).
    let moving = mook.vel.x.abs() > 5.0;
    let is_led_fast = led.is_some_and(|led| led.hurries);
    let hurries = is_led_fast || kind.is_dog() && decision.alert;
    let (run_rate, run_frames, run_row, frames_per_puff) = kind.run_cycle(hurries);
    // Against a wall, too.
    let runs = if decision.on_chute {
        has_screamed
    } else {
        dir != 0.0 && mook.grounded
    };
    let charges = kind.is_bomber() && decision.is_alert && runs;
    let raised_hands = if decision.is_ball || moved.is_tossing {
        None
    } else if who.headless {
        Some(kind.panic_cycle(false))
    } else if charges {
        // `MookSuicide.AnimateRunning` of an alerted bomber.
        let frames = if matches!(kind, MookKind::Suicide | MookKind::SuicideBig) {
            8
        } else {
            4
        };
        Some((0.0334, 21, frames, 0))
    } else if !(decision.on_chute || moving && mook.grounded) || decision.hunting {
        // `willPanicWhenOnFire` of the brute is off.
        None
    } else {
        // `ScoutMook.AnimateRunning`.
        let waves = led.is_some_and(|led| led.waves);
        (panicking || burning || is_blind || waves).then(|| kind.panic_cycle(burning))
    };
    let airborne = !mook.grounded && !decision.on_chute && !moved.climbs;
    let stands = !moving && mook.grounded && !dancing;
    let pose = (extra.as_deref())
        .filter(|_| stands && raised_hands.is_none())
        .and_then(|ex| match ex.mind.smokes() {
            _ if ex.shock.is_on() => Some(ex.shock.pose(mook.frame)),
            _ if ex.choke.is_some() => ex.choke.map(|choke| choke.pose()),
            _ if decision.nature.is_none() => None,
            Some(time) if matches!(kind, MookKind::Suicide | MookKind::SuicideBig) => {
                Some(smoking(time))
            }
            _ => ex.reflexes.pose(kind, decision.is_curious),
        });
    // Against a wall too.
    let pig_runs = decision.is_pig && dir != 0.0 && mook.grounded;
    let rate = if decision.is_ball {
        melter::FRAME_TIME
    } else if pig_runs {
        run_rate
    } else if decision.is_pig {
        if panicking || burning { 0.12 } else { 0.066 }
    } else if let Some((rate, ..)) = raised_hands {
        rate
    } else if dancing {
        0.066
    } else if let Some(pose) = pose {
        pose.frame_time
    } else if kind == MookKind::AlienBrute
        && let Some(ex) = extra.as_deref()
    {
        ex.brute.pose(mook, dir != 0.0).0
    } else if moving && !airborne {
        run_rate * if moved.lifts_weight { 1.65 } else { 1.0 }
    } else {
        0.0667
    };
    let is_crawler = matches!(kind, MookKind::AlienFaceHugger | MookKind::AlienMelter);
    if is_crawler && !decision.is_ball && airborne && mook.vel.y > 20.0 {
        // `AlienFaceHugger.Jump` and `AnimateActualJumpingFrames`.
        mook.frame = if moved.was_grounded {
            0
        } else {
            mook.frame.min(2)
        };
    }
    mook.frame_counter += dt;
    let mut frame_changed = false;
    while mook.frame_counter > rate {
        mook.frame_counter -= rate;
        mook.frame += 1;
        frame_changed = true;
        if let Some(ex) = extra.as_deref_mut().filter(|_| decision.nature.is_some()) {
            let regains_feet = ex.reflexes.next_frame(kind, stands, decision.is_curious);
            if regains_feet && ex.blast_x.abs() < 15.0 && kind.is_trooper() {
                ex.blast_x = 0.0;
            }
        }
    }
    if kind == MookKind::AlienBrute
        && let Some(ex) = extra.as_deref_mut()
    {
        let brute = &mut ex.brute;
        if mook.grounded {
            brute.air_frames = [0, 0];
        } else if frame_changed {
            brute.air_frames[usize::from(mook.vel.y <= 50.0)] += 1;
        }
        if frame_changed {
            brute.crouch = (brute.crouch - 1).max(0);
            let steps = mook.grounded && dir != 0.0;
            let heavy = if brute.charge > 0.0 {
                matches!(mook.frame % 7, 1 | 2 | 4 | 6)
            } else {
                mook.frame % 10 == 0
            };
            if steps && heavy {
                brute.shake = brute.shake.max(0.1);
            }
        }
    }
    // The panicking, burning, and charging frames raise no dust
    // (`Mook.AnimateRunning`, `MookSuicide.AnimateRunning`).
    if frame_changed
        && mook.frame % frames_per_puff == 0
        && moving
        && mook.grounded
        && kind.kicks_dust()
        && (decision.is_pig || !(panicking || burning || is_blind || charges || decision.is_ball))
    {
        emit_vfx(vfx, run_dust(pos, mook.facing, moved.bloody));
        emit_tread(treads, Walker::Unit(kind), Move::Step, pos);
    }
    if decision.is_ball
        && frame_changed
        && mook.frame % melter::FRAMES_PER_SOUND == 0
        && mook.grounded
        && mook.vel.x.abs() > 60.0
    {
        emit_sfx(sfx, Sfx::MelterRoll);
    }
    let (body_col, body_row) = if let Some(cell) = spiral_cell {
        cell
    } else if decision.is_ball {
        melter::ball_cell(mook.frame)
    } else if pig_runs {
        ((mook.frame.max(0) % run_frames) as usize, run_row)
    } else if decision.is_pig {
        // `Animal.AnimateIdle`, also in the air.
        (25 + (mook.frame.max(0) % 6) as usize, 0)
    } else if let Some((_, first, frames, row)) = raised_hands {
        ((first + mook.frame.max(0) % frames) as usize, row)
    } else if dancing {
        // `AnimateDancingFrames`.
        let (first, row) = kind.dance_cell();
        ((first + mook.frame.max(0) % 12) as usize, row)
    } else if kind.is_dog() && decision.on_chute {
        (2, 3)
    } else if let Some(pose) = pose {
        pose.cell
    } else if kind == MookKind::AlienBrute
        && let Some(ex) = extra.as_deref()
    {
        ex.brute.pose(mook, dir != 0.0).1
    } else if moved.climbs
        && let Some(led) = led
    {
        led.climbing_cell(pos)
    } else if airborne {
        kind.jump_cell(mook.vel, mook.frame)
    } else if moving && mook.grounded {
        ((mook.frame.max(0) % run_frames) as usize, run_row)
    } else if kind == MookKind::AlienXenomorph {
        // `AnimateActualIdleFrames`.
        (19 + (mook.frame.max(0) % 7) as usize, 0)
    } else {
        (0, 0)
    };
    // Detach parachute canopy once the Mook touches solid ground.
    if let Some(ex) = extra
        && let Some(para) = ex.parachute
    {
        if mook.grounded {
            commands.entity(para).try_despawn();
            ex.parachute = None;
            ex.fall_start_y = pos.y;
        } else if let Ok((_, _, mut ptf)) = para_q.get_mut(para) {
            ptf.translation.x = pos.x;
            ptf.translation.y = pos.y + MOOK_CANOPY;
        }
    }

    sprite.rect = Some(Rect::new(
        body_col as f32 * frame_w,
        body_row as f32 * frame_h,
        (body_col + 1) as f32 * frame_w,
        (body_row + 1) as f32 * frame_h,
    ));

    AnimResult {
        moving,
        airborne,
        frame_changed,
        raised_hands: raised_hands.is_some(),
        hides_gun: spiral_cell.is_some() || pose.is_some_and(|pose| pose.hides_gun),
    }
}
