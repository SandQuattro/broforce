//! Wounded / fire / decapitated jetpack death spiral (`MookJetpack.cs`).

use std::f32::consts::PI;

use bevy::prelude::*;

use super::{Mook, MookExtra, SUICIDE_DAMAGE};
use crate::audio::{Sfx, emit_sfx};
use crate::beheading::Victim;
use crate::doodads::Blaze;
use crate::doodads::mook_kinds::MookKind;
use crate::doodads::mooks::MOOK_MAX_FALL;
use crate::gore;
use crate::player::BOMBER_BLAST;
use crate::vfx::{VfxEvent, emit_vfx};

/// `MookJetpack.explosionRange`.
const JETPACK_EXPLODE_RANGE: f32 = 48.0;
/// `MookJetpack.spiralDelayDuration`.
pub const SPIRAL_DELAY_GROUND: f32 = 0.33;
/// `MookJetpack.spiralDelayDuration * 4f` when hit mid-air.
pub const SPIRAL_DELAY_AIR: f32 = 1.32;
/// `MookJetpack.HeadShot`: decapitated while hovering.
pub const SPIRAL_DELAY_HEADSHOT: f32 = 0.40;
/// `MookJetpack.deathCounter` after hitting a wall or bouncing on the ground.
const DEATH_FUSE: f32 = 0.7;

/// Per-mook state for the `MookJetpack` malfunction warning & wild spiral flight.
#[derive(Default, Debug, Clone)]
pub struct JetpackSpiral {
    /// Countdown before `StartSpiralling` (`spiralDelay`).
    pub delay: f32,
    /// True once the jetpack is actively spiralling out of control (`spiralling`).
    pub active: bool,
    /// True if spiralling began from the ground (`lowSpiralCurve`).
    pub low_curve: bool,
    /// Horizontal spiral direction (`spiralDirection = -Sign(facing)`).
    pub dir: f32,
    /// Time elapsed inside `CalculateMovement` spiral curve (`spiralCounter`).
    pub counter: f32,
    /// Countdown to final `Explode()` after wall/ground crash (`deathCounter`).
    pub death_timer: f32,
    delay_tick: f32,
    delay_count: u32,
    /// Warning vibration offset (`±1.5 px`, `spiralOffsetPosition`).
    pub offset: Vec2,
    flame_tick: f32,
}

impl JetpackSpiral {
    /// True while warning, spiralling, or counting down to detonation.
    pub fn is_busy(&self) -> bool {
        self.active || self.delay > 0.0 || self.death_timer > 0.0
    }

    /// Arms the jetpack malfunction delay (`MookJetpack.Damage` / `HeadShot`).
    pub fn trigger_delay(&mut self, duration: f32) {
        if !self.active && self.delay <= 0.0 {
            self.delay = duration;
        }
    }

    /// Steps warning jitter (`spiralDelay`) and final explosion fuse (`deathCounter`).
    /// Returns `true` when the jetpack detonates (`Explode()`).
    pub fn tick_timers(
        &mut self,
        mook: &mut Mook,
        feet: Vec2,
        dt: f32,
        sfx: &mut Option<ResMut<Messages<Sfx>>>,
        vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
    ) -> bool {
        if self.delay > 0.0 {
            self.delay -= dt;
            if self.delay <= 0.0 {
                self.delay = 0.0;
                self.offset = Vec2::ZERO;
                self.start_spiralling(mook, sfx);
            } else {
                self.delay_tick += dt;
                while self.delay_tick > 0.034 {
                    self.delay_tick -= 0.034;
                    self.delay_count = self.delay_count.wrapping_add(1);
                    let ang = self.delay_count as f32 * 2.399_963;
                    self.offset = Vec2::new(ang.cos(), ang.sin()) * 1.5;
                    if self.delay_count.is_multiple_of(2) {
                        emit_vfx(
                            vfx,
                            VfxEvent::FlamePuff {
                                pos: feet + Vec2::new(0.0, 12.0),
                            },
                        );
                    }
                }
            }
        }
        if self.death_timer > 0.0 {
            self.death_timer -= dt;
            if self.death_timer <= 0.0 {
                return true;
            }
        }
        false
    }

    /// `MookJetpack.StartSpiralling`.
    fn start_spiralling(&mut self, mook: &mut Mook, sfx: &mut Option<ResMut<Messages<Sfx>>>) {
        if mook.grounded {
            self.low_curve = true;
            self.death_timer = DEATH_FUSE;
        } else {
            self.low_curve = false;
            self.death_timer = 0.0;
        }
        self.active = true;
        self.counter = 0.0;
        self.dir = -mook.facing.signum();
        mook.vel.y = 0.0;
        mook.grounded = false;
        emit_sfx(sfx, Sfx::MookPanic);
    }

    /// `MookJetpack.CalculateMovement` when `spiralling == true`.
    pub fn step_velocity(
        &mut self,
        mook: &mut Mook,
        feet: Vec2,
        dt: f32,
        vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
    ) {
        self.flame_tick += dt;
        while self.flame_tick > 0.033 {
            self.flame_tick -= 0.033;
            let dx = if self.low_curve { 3.0 } else { -3.0 } * mook.facing.signum();
            let dy = if self.low_curve { 7.0 } else { 3.0 };
            emit_vfx(
                vfx,
                VfxEvent::FlamePuff {
                    pos: feet + Vec2::new(dx, dy),
                },
            );
        }

        if !self.low_curve {
            let wobble = (self.counter * (10.0 + (self.counter * 10.0).clamp(0.0, 12.0))).sin();
            if self.counter < 0.4 {
                mook.vel.y = (mook.vel.y + 600.0 * dt).clamp(0.0, 320.0);
                mook.vel.x = 0.0;
                self.counter += dt;
            } else if self.counter < 0.75 {
                let frac = (self.counter - 0.4) / 0.35;
                let angle = frac * PI;
                // `Math.Point3OnCircle(angle, 320f)`: x = sin(angle)*r, y = cos(angle)*r.
                mook.vel.x = angle.sin() * 320.0 * self.dir;
                mook.vel.y = angle.cos() * 320.0;
                self.counter += dt;
                if self.counter >= 0.75 {
                    mook.vel.x = 0.0;
                }
            } else {
                mook.vel.y = (mook.vel.y - 900.0 * dt).clamp(MOOK_MAX_FALL, mook.vel.y);
                mook.vel.x = 50.0 * wobble * self.dir;
                self.counter += dt;
            }
        } else {
            if self.counter < 0.2 {
                mook.vel.x = 0.0;
                mook.vel.y = (mook.vel.y + 200.0 * dt).clamp(0.0, 120.0);
            } else if self.counter < 0.95 {
                let frac = (self.counter - 0.2) / 0.75;
                let angle = frac * PI;
                let vx = angle.sin() * 240.0 * self.dir;
                if (self.dir < 0.0 && vx > mook.vel.x)
                    || (self.dir > 0.0 && vx < mook.vel.x)
                    || mook.vel.x == 0.0
                {
                    mook.vel.x = vx;
                }
                mook.vel.y = angle.cos() * 140.0;
            }
            self.counter += dt * 1.25;
        }
    }

    /// `MookJetpack.RunMovement`: hitting a wall stops the spiral and arms a `0.7 s` fuse.
    pub fn on_wall_hit(
        &mut self,
        mook: &mut Mook,
        bounce_dir: f32,
        sfx: &mut Option<ResMut<Messages<Sfx>>>,
    ) {
        self.active = false;
        self.death_timer = DEATH_FUSE;
        mook.vel = Vec2::new(bounce_dir * 80.0, 35.0);
        mook.grounded = false;
        emit_sfx(sfx, Sfx::MookDeath);
    }

    /// `MookJetpack.Land`: first crash bounces and arms `0.7 s` fuse; second crash detonates.
    pub fn on_land(&mut self, mook: &mut Mook, sfx: &mut Option<ResMut<Messages<Sfx>>>) -> bool {
        if !self.active || self.low_curve {
            return false;
        }
        if self.death_timer > 0.0 {
            return true;
        }
        mook.vel.y *= -0.75;
        mook.vel.x *= 0.5;
        mook.grounded = false;
        self.death_timer = DEATH_FUSE;
        self.active = false;
        emit_sfx(sfx, Sfx::MookDeath);
        false
    }

    /// `MookJetpack.SetSpiralFrame`: row 10, cols `0..=12` based on velocity angle.
    pub fn spiral_cell(&self, vel: Vec2) -> Option<(usize, usize)> {
        if !self.active || vel.x.abs() + vel.y.abs() <= 200.0 {
            return None;
        }
        let angle = vel.y.atan2(vel.x.abs());
        let col = (12 - ((angle / PI + 0.5) * 12.99) as i32).clamp(0, 12) as usize;
        Some((col, 10))
    }
}

/// `MookJetpack.Explode`: `48 px` terrain/unit blast, `64.8 px` fire, and gibs.
#[allow(clippy::too_many_arguments)]
pub fn explode_jetpack(
    commands: &mut Commands,
    entity: Entity,
    mook: &mut Mook,
    extra: Option<&mut MookExtra>,
    who: Victim,
    feet: Vec2,
    booms: &mut Option<ResMut<Messages<crate::player::Explosion>>>,
    sfx: &mut Option<ResMut<Messages<Sfx>>>,
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
) {
    mook.alive = false;
    if let Some(para) = extra.and_then(|e| e.parachute.take()) {
        commands.entity(para).try_despawn();
    }
    if let Some(b) = booms.as_deref_mut() {
        b.write(crate::player::Explosion {
            pos: feet,
            radius: JETPACK_EXPLODE_RANGE,
            damage: SUICIDE_DAMAGE,
            units: BOMBER_BLAST,
            ..default()
        });
    }
    commands.spawn(
        Blaze::new(JETPACK_EXPLODE_RANGE * 1.35, 1)
            .lighting_blocks()
            .at(feet),
    );
    gore::blow_apart(vfx, who, feet);
    emit_sfx(sfx, MookKind::Jetpack.voice(Sfx::MookDeath));
    commands.entity(entity).try_despawn();
    commands.entity(mook.gun).try_despawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dummy_mook(grounded: bool, facing: f32) -> Mook {
        Mook {
            vel: Vec2::ZERO,
            facing,
            grounded,
            alive: true,
            stun: 0.0,
            fire_timer: 0.0,
            fire_anim: 0.0,
            gun_frame: 0,
            frame: 0,
            frame_counter: 0.0,
            gun: Entity::PLACEHOLDER,
        }
    }

    #[test]
    fn jetpack_spiral_warning_launches_arc_then_dives_and_selects_row_10_frames() {
        let mut spiral = JetpackSpiral::default();
        let mut mook = dummy_mook(false, 1.0);
        let mut sfx = None;
        let mut vfx = None;

        spiral.trigger_delay(SPIRAL_DELAY_HEADSHOT);
        assert!(spiral.is_busy());
        assert!(!spiral.active);

        // Advance past the 0.40 s warning delay.
        for _ in 0..25 {
            assert!(!spiral.tick_timers(&mut mook, Vec2::ZERO, 1.0 / 60.0, &mut sfx, &mut vfx));
        }
        assert!(spiral.active, "spiral must activate after warning delay");
        assert_eq!(spiral.dir, -1.0, "spiral direction opposes facing");

        // Climb phase (0..0.4s): vel.y rises to 320 and spiral_cell picks row 10.
        for _ in 0..24 {
            spiral.step_velocity(&mut mook, Vec2::ZERO, 1.0 / 60.0, &mut vfx);
        }
        assert!(mook.vel.y >= 200.0, "climbing vel.y={}", mook.vel.y);
        let cell = spiral.spiral_cell(mook.vel).expect("row 10 spiral frame");
        assert_eq!(cell.1, 10);
        assert!(
            cell.0 <= 2,
            "upward climb must map near col 0, got {}",
            cell.0
        );

        // Loop & dive phase (>0.75s): vel.y flips negative.
        for _ in 0..35 {
            spiral.step_velocity(&mut mook, Vec2::ZERO, 1.0 / 60.0, &mut vfx);
        }
        assert!(
            mook.vel.y < -100.0,
            "dive phase must accelerate downward, got {}",
            mook.vel.y
        );

        // Wall impact bounces and arms 0.7 s explosion fuse.
        spiral.on_wall_hit(&mut mook, 1.0, &mut sfx);
        assert!(!spiral.active);
        assert!((spiral.death_timer - DEATH_FUSE).abs() < 1e-4);
        assert!(mook.vel.x > 50.0);

        // Countdown reaches 0 -> explodes.
        let mut exploded = false;
        for _ in 0..45 {
            if spiral.tick_timers(&mut mook, Vec2::ZERO, 1.0 / 60.0, &mut sfx, &mut vfx) {
                exploded = true;
                break;
            }
        }
        assert!(exploded, "jetpack must explode after 0.7 s wall-crash fuse");
    }

    #[test]
    fn ground_spiral_uses_low_curve_and_explodes_after_fuse() {
        let mut spiral = JetpackSpiral::default();
        let mut mook = dummy_mook(true, -1.0);
        let mut sfx = None;
        let mut vfx = None;

        spiral.trigger_delay(SPIRAL_DELAY_GROUND);
        for _ in 0..22 {
            spiral.tick_timers(&mut mook, Vec2::ZERO, 1.0 / 60.0, &mut sfx, &mut vfx);
        }
        assert!(spiral.active && spiral.low_curve);
        assert!((spiral.death_timer - DEATH_FUSE).abs() < 0.05);

        let mut exploded = false;
        for _ in 0..50 {
            spiral.step_velocity(&mut mook, Vec2::ZERO, 1.0 / 60.0, &mut vfx);
            if spiral.tick_timers(&mut mook, Vec2::ZERO, 1.0 / 60.0, &mut sfx, &mut vfx) {
                exploded = true;
                break;
            }
        }
        assert!(
            exploded,
            "grounded low-curve spiral must explode after 0.7 s"
        );
    }
}
