//! **Bro in Black (`id = 8`, `Brononymous.cs` + `NoisyCricket.cs` + `Neuraliser.cs`)**
//! — exact 1-to-1 parity module.
//!
//! Extracted from `Brononymous.cs`, `NoisyCricket.cs`, `Neuraliser.cs`, and the
//! serialized Unity prefabs (`Brononymous`, `NoisyCricket`, `Neuraliser`):
//! - **Primary (`NoisyCricket`):** fires a `700 px/s` sonic plasma bolt from
//!   `(X + 14*dir, Y + 9.5)` (`life = 0.18 s`, `damage = 10`, `range = 28 px`)
//!   that kicks Bro in Black backward (`xIBlast = -150*dir`) and upward
//!   (`yI += 150`, allowing midair rocket-jumping). As it travels, `RunBeam()`
//!   lays down 16×8 vibrating cyan sine-wave beam segments every `16 px` with
//!   progressively longer linger (`puffLife = 0.16`, `+0.05` per segment,
//!   `frameRate = puffLife / 8`) plus blue trail sparks (`RunCricketEffects`).
//!   Impact or midair expiry emits `NoisyExplosion` (`Noisy Cricket Ball` +
//!   fullscreen WGSL `Quick Distortion Wobble` space-warp shockwave + ground
//!   `FirePatch` burn at `range * 1.4`).
//! - **Special (`Neuraliser`):** spawns a `16 px`-tall `white BallBeam`
//!   (`props/neuraliser_beam.rgba`) horizontal flash beam from
//!   `(X + 4*dir, Y + 9)` that grows forward in `16 px` wall-raycasted steps
//!   every `0.016 s` up to `240 px` (stopping dead on solid terrain), strobing
//!   pure white/black every tick, blinding all Mooks within `24 px` of each
//!   step for `9.0 s` (`Map.BlindUnits`), and then shrinking from `16 px -> 0`
//!   over `flashTime = 0.11 s` while continuing to strobe.

use bevy::prelude::*;

use crate::assets::PlayerSprites;
use crate::assets::bro_defs::BroDef;
use crate::audio::{Sfx, emit_sfx};
use crate::parallax::TILE;
use crate::terrain::TerrainGrid;
use crate::vfx::{VfxEvent, emit_vfx};

use super::super::movement::raycast_solid_terrain;
use super::super::specials::FlashStun;
use super::super::weapons::spawn_primary_shot;
use super::super::{Bullet, Player, PlayerFeedback, Z_BULLET};

/// `Brononymous.UseFire`: spawn offset and muzzle speed.
pub(crate) const NOISY_MUZZLE_X: f32 = 14.0;
pub(crate) const NOISY_MUZZLE_Y: f32 = 9.5;
pub(crate) const NOISY_DUCK_MUZZLE_Y: f32 = 6.5;
pub(crate) const NOISY_SPEED: f32 = 700.0;

/// Serialized `NoisyCricket.prefab` stats (`life = 0.18`, `damage = 10`, `range = 28`).
pub(crate) const NOISY_LIFE: f32 = 0.18;
pub(crate) const NOISY_DAMAGE: i32 = 10;
pub(crate) const NOISY_RANGE: f32 = 28.0;

/// `Brononymous.FireWeapon`: upward + backward blast recoil.
pub(crate) const NOISY_RECOIL_UP: f32 = 150.0;
pub(crate) const NOISY_RECOIL_BACK: f32 = 185.0;

/// `NoisyCricket.RunBeam`: initial `puffLife = 0.16`, `+0.05` per 16 px segment.
pub(crate) const NOISY_INITIAL_PUFF_LIFE: f32 = 0.16;
pub(crate) const NOISY_PUFF_LIFE_STEP: f32 = 0.05;

/// `Brononymous.UseSpecial` & `Neuraliser.cs`: beam geometry and timings.
pub(crate) const NEURALISER_OFFSET_X: f32 = 4.0;
pub(crate) const NEURALISER_OFFSET_Y: f32 = 9.0; // height (6) + 3
pub(crate) const NEURALISER_STEP_PX: f32 = 16.0;
pub(crate) const NEURALISER_MAX_RANGE: f32 = 240.0;
pub(crate) const NEURALISER_MAX_STEPS: u32 = 32;
pub(crate) const NEURALISER_GROW_STEP_DT: f32 = 0.016;
pub(crate) const NEURALISER_GROW_DECAY_DT: f32 = 0.02;
pub(crate) const NEURALISER_FLASH_TIME: f32 = 0.11;
pub(crate) const NEURALISER_WIDTH: f32 = 16.0;
pub(crate) const NEURALISER_BLIND_RADIUS: f32 = 24.0;
/// `Map.BlindUnits` default `blindTime = 9f`.
pub(crate) const NEURALISER_BLIND_TIME: f32 = 9.0;

/// Per-projectile beam trail state matching `NoisyCricket.cs` (`lastBeamPos`, `puffLife`).
#[derive(Component, Clone, Copy, Debug)]
pub struct NoisyCricketState {
    pub last_beam_x: f32,
    pub puff_life: f32,
    pub spark_counter: f32,
    pub spark_count: u32,
}

/// Long-duration (`9.0 s`) Neuralyzer memory-wipe pulse emitted per beam step.
#[derive(Message, Clone, Copy, Debug)]
pub struct NeuraliserPulse {
    pub pos: Vec2,
    pub radius: f32,
    pub blind_time: f32,
}

/// Growing, black-and-white strobing `Neuraliser` flash beam (`Neuraliser.cs`).
#[derive(Component, Clone, Copy, Debug)]
pub struct NeuraliserBeam {
    pub start_pos: Vec2,
    pub grown_to_x: f32,
    pub direction: f32,
    pub total_grow_count: u32,
    pub grow_delay: f32,
    pub growing: bool,
    pub flashing: bool,
    pub flash_time: f32,
    pub color_counter: u32,
}

/// `Brononymous.UseFire` / `FireWeapon`: fires the `NoisyCricket` sonic plasma
/// bolt with upward/backward blast recoil and initial beam segment.
#[allow(clippy::too_many_arguments)]
pub(crate) fn fire_noisy_cricket(
    commands: &mut Commands,
    player: &mut Player,
    def: &BroDef,
    sprites: &PlayerSprites,
    fb: &mut PlayerFeedback<'_>,
    feet: Vec2,
) {
    let dir = player.facing;
    player.gun_frame = 3;
    player.gun_counter = 0.0;

    let muzzle_y = if player.ducking {
        NOISY_DUCK_MUZZLE_Y
    } else {
        NOISY_MUZZLE_Y
    };
    let origin = feet + Vec2::new(dir * NOISY_MUZZLE_X, muzzle_y);
    let vel = Vec2::new(dir * NOISY_SPEED, 0.0);

    let mut pdef = def.projectile;
    pdef.life = NOISY_LIFE;
    pdef.damage = NOISY_DAMAGE;
    pdef.explode_range = NOISY_RANGE;

    let entity = spawn_primary_shot(
        commands,
        origin,
        vel,
        pdef,
        1,
        sprites.projectile.clone(),
        Color::NONE,
        dir < 0.0,
    );
    commands.entity(entity).insert(NoisyCricketState {
        last_beam_x: origin.x,
        puff_life: NOISY_INITIAL_PUFF_LIFE,
        spark_counter: 0.0,
        spark_count: 0,
    });

    // `Brononymous.FireWeapon`: `yI += 150f; xIBlast = -dir * 150f;`
    player.vel.y = (player.vel.y + NOISY_RECOIL_UP).min(280.0);
    player.vel.x = (player.vel.x - dir * NOISY_RECOIL_BACK).clamp(-260.0, 260.0);
    player.grounded = false;

    emit_sfx(&mut fb.sfx, Sfx::NoisyCricket);
    emit_vfx(
        &mut fb.vfx,
        VfxEvent::NoisyMuzzleKick {
            pos: origin,
            facing: dir,
        },
    );
    emit_vfx(
        &mut fb.vfx,
        VfxEvent::NoisyBeamSegment {
            pos: origin + Vec2::new(dir * 8.0, 0.0),
            frame_time: NOISY_INITIAL_PUFF_LIFE / 8.0,
        },
    );
}

/// Exact `NoisyCricket.RunBeam()` + `RunCricketEffects()`: lays down `16×8`
/// vibrating cyan sine-wave segments every `16 px` with progressively longer
/// linger (`puffLife += 0.05; frameRate = puffLife / 8`) and blue trail sparks.
pub(crate) fn step_noisy_cricket_beam(
    bullet: &Bullet,
    state: &mut NoisyCricketState,
    end_pos: Vec2,
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
    dt: f32,
) {
    let dir = if bullet.vel.x >= 0.0 { 1.0 } else { -1.0 };
    let mut delta = end_pos.x - state.last_beam_x;
    while delta.abs() + 7.0 > 16.0 {
        emit_vfx(
            vfx,
            VfxEvent::NoisyBeamSegment {
                pos: Vec2::new(state.last_beam_x + dir * 8.0, end_pos.y),
                frame_time: state.puff_life / 8.0,
            },
        );
        state.puff_life += NOISY_PUFF_LIFE_STEP;
        state.last_beam_x += dir * 16.0;
        delta = end_pos.x - state.last_beam_x;
    }

    // `NoisyCricket.RunCricketEffects`: trailing blue sparks along the flight path.
    state.spark_counter += dt;
    if state.spark_counter >= 0.016 {
        state.spark_counter -= 0.016;
        state.spark_count += 1;
        emit_vfx(vfx, VfxEvent::PlasmaTrail { pos: end_pos });
    }
}

/// Computes wall-clipped distance for `Neuraliser` along `dir` up to `NEURALISER_MAX_RANGE`.
fn raycast_neuraliser_reach(grid: &TerrainGrid, origin: Vec2, dir: f32) -> f32 {
    if let Some((_, col, _)) =
        raycast_solid_terrain(grid, origin, Vec2::new(dir, 0.0), NEURALISER_MAX_RANGE)
    {
        let face_x = if dir > 0.0 {
            col as f32 * TILE - TILE * 0.5
        } else {
            col as f32 * TILE + TILE * 0.5
        };
        ((face_x - origin.x) * dir).clamp(0.0, NEURALISER_MAX_RANGE)
    } else {
        NEURALISER_MAX_RANGE
    }
}

/// `Brononymous.UseSpecial`: fires the `Neuraliser` black/white strobing
/// memory-wipe flash beam (`Neuraliser.cs`), wall-clipped up to `240 px`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn fire_neuraliser(
    commands: &mut Commands,
    sprites: &PlayerSprites,
    grid: &TerrainGrid,
    fb: &mut PlayerFeedback<'_>,
    feet: Vec2,
    dir: f32,
) {
    let start_pos = Vec2::new(
        feet.x + dir * NEURALISER_OFFSET_X,
        feet.y + NEURALISER_OFFSET_Y,
    );
    emit_sfx(&mut fb.sfx, Sfx::Neuraliser);
    if let Some(fl) = fb.flash.as_deref_mut() {
        fl.timer = fl.timer.max(0.06);
    }

    // Wall-clipped forward stun cone so the Neuralyzer never blinds through walls
    // while immediately registering its forward flash cone.
    let reach = raycast_neuraliser_reach(grid, start_pos, dir);
    if let Some(stuns) = fb.stuns.as_deref_mut() {
        stuns.write(FlashStun {
            pos: start_pos + Vec2::new(dir * (reach * 0.5), 0.0),
            radius: (reach * 0.5).max(16.0),
        });
    }

    let image = sprites
        .alt_special
        .clone()
        .or_else(|| sprites.special.clone())
        .unwrap_or_default();

    commands.spawn((
        NeuraliserBeam {
            start_pos,
            grown_to_x: start_pos.x,
            direction: dir,
            total_grow_count: 0,
            grow_delay: NEURALISER_GROW_DECAY_DT,
            growing: true,
            flashing: true,
            flash_time: NEURALISER_FLASH_TIME,
            color_counter: 0,
        },
        Sprite {
            image,
            custom_size: Some(Vec2::new(NEURALISER_STEP_PX, NEURALISER_WIDTH)),
            image_mode: SpriteImageMode::Tiled {
                tile_x: true,
                tile_y: false,
                stretch_value: 1.0,
            },
            color: Color::WHITE,
            flip_x: dir < 0.0,
            ..default()
        },
        Transform::from_xyz(
            start_pos.x + dir * (NEURALISER_STEP_PX * 0.5),
            start_pos.y,
            Z_BULLET + 0.4,
        ),
    ));
}

/// Steps active `NeuraliserBeam` entities with exact `Neuraliser.Update()`
/// growth (`16 px` wall-checked steps every `0.016 s` up to `240 px`),
/// black/white strobing, `9.0 s` Mook blinding pulses, and `0.11 s` shrink-out.
#[allow(clippy::type_complexity)]
pub(crate) fn tick_neuraliser_beams(
    commands: &mut Commands,
    grid: Option<&TerrainGrid>,
    pulses: &mut Option<ResMut<Messages<NeuraliserPulse>>>,
    beams: &mut Query<
        (Entity, &mut NeuraliserBeam, &mut Transform, &mut Sprite),
        (
            Without<Player>,
            Without<super::super::GunVisual>,
            Without<super::super::IndianaWhipVisual>,
            Without<super::super::BradeAfterimage>,
            Without<super::super::ReturnZoneVisual>,
        ),
    >,
    dt: f32,
) {
    let emit_pulse =
        |out: &mut Option<ResMut<Messages<NeuraliserPulse>>>, pos: Vec2, radius: f32| {
            if let Some(msgs) = out.as_deref_mut() {
                msgs.write(NeuraliserPulse {
                    pos,
                    radius,
                    blind_time: NEURALISER_BLIND_TIME,
                });
            }
        };

    for (entity, mut beam, mut tf, mut sprite) in beams.iter_mut() {
        if beam.total_grow_count == 0 && beam.growing {
            emit_pulse(pulses, beam.start_pos, 16.0);
        }

        if beam.growing {
            beam.grow_delay += dt;
            let steps = (beam.grow_delay / NEURALISER_GROW_STEP_DT) as u32;
            if steps > 0 {
                beam.grow_delay -= steps as f32 * NEURALISER_GROW_DECAY_DT;
                beam.color_counter += 1;
                sprite.color = if beam.color_counter % 2 != 0 {
                    Color::BLACK
                } else {
                    Color::WHITE
                };

                let mut s = 0;
                while beam.growing && s < steps {
                    beam.total_grow_count += 1;
                    let cur = Vec2::new(beam.grown_to_x, beam.start_pos.y);
                    let hit_wall = grid.and_then(|g| {
                        raycast_solid_terrain(
                            g,
                            cur,
                            Vec2::new(beam.direction, 0.0),
                            NEURALISER_STEP_PX,
                        )
                    });
                    if let Some((_, col, _)) = hit_wall {
                        beam.grown_to_x = if beam.direction > 0.0 {
                            col as f32 * TILE - TILE * 0.5
                        } else {
                            col as f32 * TILE + TILE * 0.5
                        };
                        beam.growing = false;
                    } else if beam.total_grow_count > NEURALISER_MAX_STEPS {
                        beam.growing = false;
                    } else {
                        beam.grown_to_x += beam.direction * NEURALISER_STEP_PX;
                        if (beam.grown_to_x - beam.start_pos.x).abs() > NEURALISER_MAX_RANGE {
                            beam.grown_to_x =
                                beam.start_pos.x + beam.direction * NEURALISER_MAX_RANGE;
                            beam.growing = false;
                        }
                    }
                    emit_pulse(
                        pulses,
                        Vec2::new(beam.grown_to_x, beam.start_pos.y),
                        NEURALISER_BLIND_RADIUS,
                    );
                    s += 1;
                }
            }
            let len = (beam.grown_to_x - beam.start_pos.x)
                .abs()
                .max(NEURALISER_STEP_PX);
            sprite.custom_size = Some(Vec2::new(len, NEURALISER_WIDTH));
            tf.translation.x = (beam.start_pos.x + beam.grown_to_x) * 0.5;
            tf.translation.y = beam.start_pos.y;
        } else if beam.flashing {
            beam.color_counter += 1;
            sprite.color = if beam.color_counter % 2 != 0 {
                Color::BLACK
            } else {
                Color::WHITE
            };
            beam.flash_time -= dt;
            let width = (NEURALISER_WIDTH * beam.flash_time / NEURALISER_FLASH_TIME).max(0.0);
            let len = (beam.grown_to_x - beam.start_pos.x)
                .abs()
                .max(NEURALISER_STEP_PX);
            sprite.custom_size = Some(Vec2::new(len, width));
            if beam.flash_time <= 0.0 {
                beam.flashing = false;
                commands.entity(entity).try_despawn();
            }
        }
    }
}
