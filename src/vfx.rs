//! Authentic Broforce combat VFX: multi-layered fireball & smoke explosions,
//! muzzle flashes, blood bursts & spinning gibs, terrain debris, Mook `!` alert
//! reaction bubbles, and trauma-based camera screen shake.

use std::path::Path;

use bevy::prelude::*;

use crate::assets::{read_rgba_file, rgba_to_image};
use crate::cutscene::CutsceneState;
use crate::flow::MissionFail;
use crate::terrain::{TerrainGrid, collides_solid_centered};

pub const Z_VFX: f32 = -78.0;
const Z_VFX_STEP: f32 = 1e-4;
const MAX_DEBRIS: usize = 260;
const DEBRIS_GRAVITY: f32 = 680.0;
const MAX_DT: f32 = 0.0334;

#[derive(Resource, Clone)]
pub struct VfxSprites {
    pub explosion_large: Handle<Image>,
    pub explosion_small: Handle<Image>,
    pub smoke: Handle<Image>,
    pub blood_explode: Handle<Image>,
    pub blood_drop: Handle<Image>,
    pub flesh_bit: Handle<Image>,
    pub dirt_shrapnel: Handle<Image>,
    pub grass_shrapnel: Handle<Image>,
    pub wood_shrapnel: Handle<Image>,
    pub muzzle_flash: Handle<Image>,
    pub exclamation: Handle<Image>,
}

impl VfxSprites {
    pub fn load(root: &Path, images: &mut Assets<Image>) -> Self {
        let load = |rel: &str, images: &mut Assets<Image>| -> Handle<Image> {
            let path = root.join(rel);
            match read_rgba_file(&path) {
                Ok((w, h, px)) => images.add(rgba_to_image(w, h, px, false)),
                Err(err) => {
                    error!(%err);
                    images.add(rgba_to_image(2, 2, [255, 0, 255, 255].repeat(4), false))
                }
            }
        };
        Self {
            explosion_large: load("vfx/explosion_large.rgba", images),
            explosion_small: load("vfx/explosion_small.rgba", images),
            smoke: load("vfx/smoke.rgba", images),
            blood_explode: load("vfx/blood_explode.rgba", images),
            blood_drop: load("vfx/blood_drop.rgba", images),
            flesh_bit: load("vfx/flesh_bit.rgba", images),
            dirt_shrapnel: load("vfx/dirt_shrapnel.rgba", images),
            grass_shrapnel: load("vfx/grass_shrapnel.rgba", images),
            wood_shrapnel: load("vfx/wood_shrapnel.rgba", images),
            muzzle_flash: load("vfx/muzzle_flash.rgba", images),
            exclamation: load("vfx/exclamation.rgba", images),
        }
    }
}

/// Trauma-based screen shake applied cleanly on top of `follow_camera`.
#[derive(Resource, Default, Debug, Clone)]
pub struct CameraShake {
    pub trauma: f32,
    pub timer: f32,
    pub last_offset: Vec2,
}

impl CameraShake {
    pub fn add(&mut self, amount: f32) {
        self.trauma = (self.trauma + amount).clamp(0.0, 1.35);
    }

    pub fn step(&mut self, dt: f32) -> Vec2 {
        if self.trauma <= 0.001 {
            self.trauma = 0.0;
            self.last_offset = Vec2::ZERO;
            return Vec2::ZERO;
        }
        self.timer += dt;
        let mag = (self.trauma * self.trauma) * 7.5;
        let ox = (self.timer * 73.0).sin() * mag;
        let oy = (self.timer * 97.0 + 1.3).cos() * mag;
        self.trauma = (self.trauma - 2.6 * dt).max(0.0);
        self.last_offset = Vec2::new(ox, oy);
        self.last_offset
    }
}

/// Combat visual effect requests dispatched from gameplay systems.
#[derive(Message, Clone, Copy, Debug)]
pub enum VfxEvent {
    Explosion { pos: Vec2, radius: f32 },
    BloodBurst { pos: Vec2, count: u8, big: bool },
    WoodDebris { pos: Vec2 },
    TileChip { pos: Vec2, wood: bool, count: u8 },
    MuzzleFlash { pos: Vec2, facing: f32 },
    AlertBubble { pos: Vec2 },
}

/// Helper so gameplay systems can emit VFX without failing in minimal headless
/// unit tests that do not register `Messages<VfxEvent>`.
pub fn emit_vfx(out: &mut Option<ResMut<Messages<VfxEvent>>>, ev: VfxEvent) {
    if let Some(msgs) = out.as_deref_mut() {
        msgs.write(ev);
    }
}

/// One-shot horizontal sprite-sheet animation (explosions, smoke, blood burst,
/// muzzle flash, `!` alert bubble).
#[derive(Component)]
pub struct AnimatedVfx {
    pub frame_w: f32,
    pub frame_h: f32,
    pub start_frame: usize,
    pub frames: usize,
    pub frame_time: f32,
    pub delay: f32,
    pub elapsed: f32,
    pub vel: Vec2,
}

/// Ballistic particle (blood droplets, spinning gibs, dirt/grass/wood shrapnel).
#[derive(Component)]
pub struct DebrisParticle {
    pub vel: Vec2,
    pub spin: f32,
    pub life: f32,
    pub max_life: f32,
    pub half: Vec2,
    pub bounce: f32,
}

fn next_unit(seed: &mut u32) -> f32 {
    if *seed == 0 {
        *seed = 0x4252_4F56;
    }
    *seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    ((*seed >> 8) as f32) / ((1u32 << 24) as f32)
}

fn next_z(seq: &mut u32, layer_bias: f32) -> f32 {
    let z = Z_VFX + layer_bias + ((*seq % 40_000) as f32) * Z_VFX_STEP;
    *seq = seq.wrapping_add(1);
    z
}

#[allow(clippy::too_many_arguments)]
pub fn spawn_vfx(
    mut commands: Commands,
    sprites: Option<Res<VfxSprites>>,
    mut shake: Option<ResMut<CameraShake>>,
    mut reader: MessageReader<VfxEvent>,
    debris_q: Query<(), With<DebrisParticle>>,
    mut rng: Local<u32>,
    mut seq: Local<u32>,
) {
    let Some(sprites) = sprites else {
        reader.clear();
        return;
    };
    let mut active_debris = debris_q.iter().count();
    for &ev in reader.read() {
        match ev {
            VfxEvent::Explosion { pos, radius } => {
                let scale = (radius / 36.0).clamp(0.65, 1.85);
                if let Some(s) = shake.as_deref_mut() {
                    s.add((radius / 48.0).clamp(0.35, 0.95));
                }
                // Central large fireball (`ExplosionBallLarge`: frames 1..32, starting
                // on the bright white flash rather than the black silhouette f0).
                commands.spawn((
                    Sprite {
                        image: sprites.explosion_large.clone(),
                        rect: Some(Rect::new(64.0, 0.0, 128.0, 64.0)),
                        custom_size: Some(Vec2::splat(64.0 * scale)),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y, next_z(&mut seq, 2.0)),
                    AnimatedVfx {
                        frame_w: 64.0,
                        frame_h: 64.0,
                        start_frame: 1,
                        frames: 31,
                        frame_time: 0.017,
                        delay: 0.0,
                        elapsed: 0.0,
                        vel: Vec2::ZERO,
                    },
                ));
                // Orbiting secondary fireballs (`ExplosionSmallBall`: frames 1..20).
                let puff_count = if radius >= 44.0 { 4 } else { 2 };
                for i in 0..puff_count {
                    let ang = (i as f32 / puff_count as f32) * std::f32::consts::TAU
                        + next_unit(&mut rng) * 0.9;
                    let dist = radius * (0.28 + next_unit(&mut rng) * 0.34);
                    let off = Vec2::new(ang.cos(), ang.sin()) * dist;
                    let delay = 0.03 + next_unit(&mut rng) * 0.07;
                    commands.spawn((
                        Sprite {
                            image: sprites.explosion_small.clone(),
                            rect: Some(Rect::new(32.0, 0.0, 64.0, 32.0)),
                            custom_size: Some(Vec2::splat(32.0 * scale.min(1.35))),
                            ..default()
                        },
                        Transform::from_xyz(pos.x + off.x, pos.y + off.y, next_z(&mut seq, 2.2)),
                        Visibility::Hidden,
                        AnimatedVfx {
                            frame_w: 32.0,
                            frame_h: 32.0,
                            start_frame: 1,
                            frames: 19,
                            frame_time: 0.02,
                            delay,
                            elapsed: 0.0,
                            vel: Vec2::new(off.x * 0.6, 18.0),
                        },
                    ));
                }
                // Rising dark smoke puffs (`smoke1`: 13 frames of 32x32).
                for _ in 0..3 {
                    let ox = (next_unit(&mut rng) * 2.0 - 1.0) * radius * 0.45;
                    let oy = (next_unit(&mut rng) * 2.0 - 1.0) * radius * 0.3;
                    let delay = 0.06 + next_unit(&mut rng) * 0.1;
                    commands.spawn((
                        Sprite {
                            image: sprites.smoke.clone(),
                            rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                            custom_size: Some(Vec2::splat(28.0 + next_unit(&mut rng) * 14.0)),
                            color: Color::srgba(1.0, 1.0, 1.0, 0.85),
                            ..default()
                        },
                        Transform::from_xyz(pos.x + ox, pos.y + oy, next_z(&mut seq, 0.8)),
                        Visibility::Hidden,
                        AnimatedVfx {
                            frame_w: 32.0,
                            frame_h: 32.0,
                            start_frame: 0,
                            frames: 13,
                            frame_time: 0.038,
                            delay,
                            elapsed: 0.0,
                            vel: Vec2::new(ox * 0.5, 30.0 + next_unit(&mut rng) * 25.0),
                        },
                    ));
                }
                // Flying dirt & grass chunks.
                let chunks = if radius >= 44.0 { 10 } else { 6 };
                for i in 0..chunks {
                    if active_debris >= MAX_DEBRIS {
                        break;
                    }
                    active_debris += 1;
                    let ang = std::f32::consts::PI * (0.1 + next_unit(&mut rng) * 0.8);
                    let spd = 90.0 + next_unit(&mut rng) * 190.0;
                    let (img, sz) = if i % 3 == 0 {
                        (sprites.grass_shrapnel.clone(), Vec2::new(8.0, 4.0))
                    } else {
                        (sprites.dirt_shrapnel.clone(), Vec2::new(5.0, 5.0))
                    };
                    let life = 0.55 + next_unit(&mut rng) * 0.65;
                    commands.spawn((
                        Sprite {
                            image: img,
                            custom_size: Some(sz),
                            ..default()
                        },
                        Transform::from_xyz(pos.x, pos.y, next_z(&mut seq, 1.4)),
                        DebrisParticle {
                            vel: Vec2::new(ang.cos() * spd, ang.sin() * spd),
                            spin: (next_unit(&mut rng) * 2.0 - 1.0) * 18.0,
                            life,
                            max_life: life,
                            half: sz * 0.4,
                            bounce: 0.4,
                        },
                    ));
                }
            }
            VfxEvent::BloodBurst { pos, count, big } => {
                if let Some(s) = shake.as_deref_mut() {
                    s.add(if big { 0.38 } else { 0.16 });
                }
                let scale = if big { 1.35 } else { 1.0 };
                // Original `BloodSprayExplode1`: 8 frames of 32x32.
                commands.spawn((
                    Sprite {
                        image: sprites.blood_explode.clone(),
                        rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                        custom_size: Some(Vec2::splat(32.0 * scale)),
                        flip_x: next_unit(&mut rng) > 0.5,
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y, next_z(&mut seq, 1.6)),
                    AnimatedVfx {
                        frame_w: 32.0,
                        frame_h: 32.0,
                        start_frame: 0,
                        frames: 8,
                        frame_time: 0.032,
                        delay: 0.0,
                        elapsed: 0.0,
                        vel: Vec2::ZERO,
                    },
                ));
                let gibs = if big { 5 } else { 3 };
                for i in 0..(count as usize + gibs) {
                    if active_debris >= MAX_DEBRIS {
                        break;
                    }
                    active_debris += 1;
                    let ang = std::f32::consts::PI * (0.08 + next_unit(&mut rng) * 0.84);
                    let spd = 75.0 + next_unit(&mut rng) * 165.0;
                    let is_gib = i < gibs;
                    let (img, sz) = if is_gib {
                        (sprites.flesh_bit.clone(), Vec2::splat(7.0))
                    } else {
                        (sprites.blood_drop.clone(), Vec2::splat(3.5))
                    };
                    let life = 0.65 + next_unit(&mut rng) * 0.7;
                    commands.spawn((
                        Sprite {
                            image: img,
                            custom_size: Some(sz),
                            ..default()
                        },
                        Transform::from_xyz(pos.x, pos.y, next_z(&mut seq, 1.2)),
                        DebrisParticle {
                            vel: Vec2::new(ang.cos() * spd, ang.sin() * spd),
                            spin: if is_gib {
                                (next_unit(&mut rng) * 2.0 - 1.0) * 16.0
                            } else {
                                0.0
                            },
                            life,
                            max_life: life,
                            half: Vec2::splat(2.0),
                            bounce: if is_gib { 0.35 } else { 0.15 },
                        },
                    ));
                }
            }
            VfxEvent::WoodDebris { pos } => {
                for _ in 0..5 {
                    if active_debris >= MAX_DEBRIS {
                        break;
                    }
                    active_debris += 1;
                    let ang = std::f32::consts::PI * (0.12 + next_unit(&mut rng) * 0.76);
                    let spd = 80.0 + next_unit(&mut rng) * 130.0;
                    let life = 0.6 + next_unit(&mut rng) * 0.5;
                    commands.spawn((
                        Sprite {
                            image: sprites.wood_shrapnel.clone(),
                            custom_size: Some(Vec2::splat(10.0)),
                            ..default()
                        },
                        Transform::from_xyz(pos.x, pos.y, next_z(&mut seq, 1.3)),
                        DebrisParticle {
                            vel: Vec2::new(ang.cos() * spd, ang.sin() * spd),
                            spin: (next_unit(&mut rng) * 2.0 - 1.0) * 15.0,
                            life,
                            max_life: life,
                            half: Vec2::splat(3.0),
                            bounce: 0.4,
                        },
                    ));
                }
            }
            VfxEvent::TileChip { pos, wood, count } => {
                for _ in 0..count {
                    if active_debris >= MAX_DEBRIS {
                        break;
                    }
                    active_debris += 1;
                    let ang = std::f32::consts::PI * (0.1 + next_unit(&mut rng) * 0.8);
                    let spd = 55.0 + next_unit(&mut rng) * 110.0;
                    let life = 0.3 + next_unit(&mut rng) * 0.35;
                    let (img, sz) = if wood {
                        (sprites.wood_shrapnel.clone(), Vec2::splat(7.0))
                    } else {
                        (sprites.dirt_shrapnel.clone(), Vec2::splat(4.0))
                    };
                    commands.spawn((
                        Sprite {
                            image: img,
                            custom_size: Some(sz),
                            ..default()
                        },
                        Transform::from_xyz(pos.x, pos.y, next_z(&mut seq, 1.35)),
                        DebrisParticle {
                            vel: Vec2::new(ang.cos() * spd, ang.sin() * spd),
                            spin: (next_unit(&mut rng) * 2.0 - 1.0) * 16.0,
                            life,
                            max_life: life,
                            half: sz * 0.4,
                            bounce: 0.35,
                        },
                    ));
                }
            }
            VfxEvent::MuzzleFlash { pos, facing } => {
                if let Some(s) = shake.as_deref_mut() {
                    s.add(0.045);
                }
                commands.spawn((
                    Sprite {
                        image: sprites.muzzle_flash.clone(),
                        rect: Some(Rect::new(0.0, 0.0, 16.0, 16.0)),
                        custom_size: Some(Vec2::splat(16.0)),
                        flip_x: facing < 0.0,
                        ..default()
                    },
                    Transform::from_xyz(pos.x + facing * 3.0, pos.y, next_z(&mut seq, 2.5)),
                    AnimatedVfx {
                        frame_w: 16.0,
                        frame_h: 16.0,
                        start_frame: 0,
                        frames: 4,
                        frame_time: 0.018,
                        delay: 0.0,
                        elapsed: 0.0,
                        vel: Vec2::ZERO,
                    },
                ));
            }
            VfxEvent::AlertBubble { pos } => {
                // Original `ExclamationMark2`: 17 frames of 32x32 rising above head.
                commands.spawn((
                    Sprite {
                        image: sprites.exclamation.clone(),
                        rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                        custom_size: Some(Vec2::splat(28.0)),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y, next_z(&mut seq, 2.8)),
                    AnimatedVfx {
                        frame_w: 32.0,
                        frame_h: 32.0,
                        start_frame: 0,
                        frames: 17,
                        frame_time: 0.036,
                        delay: 0.0,
                        elapsed: 0.0,
                        vel: Vec2::new(0.0, 10.0),
                    },
                ));
            }
        }
    }
}

/// Advances active sprite-sheet VFX and ballistic debris particles.
pub fn update_vfx(
    mut commands: Commands,
    time: Res<Time>,
    grid: Option<Res<TerrainGrid>>,
    cutscene: Option<Res<CutsceneState>>,
    fail: Option<Res<MissionFail>>,
    mut anims: Query<(
        Entity,
        &mut AnimatedVfx,
        &mut Sprite,
        &mut Transform,
        &mut Visibility,
    )>,
    mut debris: Query<
        (Entity, &mut DebrisParticle, &mut Sprite, &mut Transform),
        Without<AnimatedVfx>,
    >,
) {
    if cutscene.is_some_and(|c| c.active) || fail.is_some_and(|f| f.active) {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, MAX_DT);

    for (entity, mut vfx, mut sprite, mut tf, mut vis) in &mut anims {
        if vfx.delay > 0.0 {
            vfx.delay -= dt;
            if vfx.delay <= 0.0 {
                *vis = Visibility::Inherited;
            }
            continue;
        }
        *vis = Visibility::Inherited;
        vfx.elapsed += dt;
        tf.translation.x += vfx.vel.x * dt;
        tf.translation.y += vfx.vel.y * dt;
        let frame = (vfx.elapsed / vfx.frame_time) as usize;
        if frame >= vfx.frames {
            commands.entity(entity).try_despawn();
            continue;
        }
        let col = (vfx.start_frame + frame) as f32;
        sprite.rect = Some(Rect::new(
            col * vfx.frame_w,
            0.0,
            (col + 1.0) * vfx.frame_w,
            vfx.frame_h,
        ));
    }

    for (entity, mut p, mut sprite, mut tf) in &mut debris {
        p.life -= dt;
        if p.life <= 0.0 {
            commands.entity(entity).try_despawn();
            continue;
        }
        p.vel.y -= DEBRIS_GRAVITY * dt;
        let prev = tf.translation.truncate();
        let mut next = prev + p.vel * dt;
        if let Some(grid) = grid.as_deref() {
            if collides_solid_centered(grid, Vec2::new(next.x, prev.y), p.half) {
                p.vel.x = -p.vel.x * p.bounce;
                next.x = prev.x;
            }
            if collides_solid_centered(grid, Vec2::new(next.x, next.y), p.half) {
                p.vel.y = -p.vel.y * p.bounce;
                p.vel.x *= 0.65;
                if p.vel.y.abs() < 24.0 {
                    p.vel.y = 0.0;
                    p.spin = 0.0;
                }
                next.y = prev.y;
            }
        }
        tf.translation.x = next.x;
        tf.translation.y = next.y;
        if p.spin != 0.0 {
            tf.rotate_z(p.spin * dt);
        }
        let fade = (p.life / (p.max_life * 0.35)).clamp(0.0, 1.0);
        sprite.color = Color::srgba(1.0, 1.0, 1.0, fade);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn test_sprites() -> VfxSprites {
        VfxSprites {
            explosion_large: Handle::default(),
            explosion_small: Handle::default(),
            smoke: Handle::default(),
            blood_explode: Handle::default(),
            blood_drop: Handle::default(),
            flesh_bit: Handle::default(),
            dirt_shrapnel: Handle::default(),
            grass_shrapnel: Handle::default(),
            wood_shrapnel: Handle::default(),
            muzzle_flash: Handle::default(),
            exclamation: Handle::default(),
        }
    }

    #[test]
    fn camera_shake_adds_trauma_and_decays_to_zero() {
        let mut shake = CameraShake::default();
        shake.add(0.8);
        let first = shake.step(1.0 / 60.0);
        assert!(
            first.length() > 0.5,
            "shake produces visible offset: {first:?}"
        );
        for _ in 0..60 {
            shake.step(1.0 / 60.0);
        }
        assert_eq!(shake.trauma, 0.0);
        assert_eq!(shake.step(1.0 / 60.0), Vec2::ZERO);
    }

    #[test]
    fn explosion_blood_and_alert_vfx_spawn_and_expire_cleanly() {
        let mut app = App::new();
        app.add_message::<VfxEvent>();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(test_sprites());
        app.insert_resource(CameraShake::default());
        app.add_systems(
            Update,
            (
                |mut time: ResMut<Time>| {
                    time.advance_by(Duration::from_secs_f64(1.0 / 60.0));
                },
                spawn_vfx,
                update_vfx,
            )
                .chain(),
        );
        {
            let mut msgs = app.world_mut().resource_mut::<Messages<VfxEvent>>();
            msgs.write(VfxEvent::Explosion {
                pos: Vec2::new(100.0, 100.0),
                radius: 48.0,
            });
            msgs.write(VfxEvent::BloodBurst {
                pos: Vec2::new(120.0, 100.0),
                count: 6,
                big: false,
            });
            msgs.write(VfxEvent::AlertBubble {
                pos: Vec2::new(140.0, 128.0),
            });
            msgs.write(VfxEvent::MuzzleFlash {
                pos: Vec2::new(80.0, 100.0),
                facing: 1.0,
            });
        }
        app.update();
        let anim_count = app
            .world_mut()
            .query::<&AnimatedVfx>()
            .iter(app.world())
            .count();
        let debris_count = app
            .world_mut()
            .query::<&DebrisParticle>()
            .iter(app.world())
            .count();
        assert!(
            anim_count >= 10,
            "spawned fireballs, smoke, blood, alert, flash ({anim_count})"
        );
        assert!(
            debris_count >= 15,
            "spawned shrapnel, blood drops, gibs ({debris_count})"
        );
        assert!(app.world().resource::<CameraShake>().trauma > 0.5);

        // Advance 2.5 s so every animated VFX and particle finishes and despawns.
        for _ in 0..160 {
            app.update();
        }
        assert_eq!(
            app.world_mut()
                .query::<&AnimatedVfx>()
                .iter(app.world())
                .count(),
            0
        );
        assert_eq!(
            app.world_mut()
                .query::<&DebrisParticle>()
                .iter(app.world())
                .count(),
            0
        );
    }
}
