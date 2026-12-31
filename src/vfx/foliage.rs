use bevy::prelude::*;

use super::{
    DebrisParticle, MAX_DEBRIS, MAX_DT, VfxEvent, VfxSprites, next_unit, next_z, throw_bit_tinted,
};
use crate::assets::decor_prefabs::Bits;
use crate::cutscene::CutsceneState;
use crate::doodads::EnemyBullet;
use crate::level::BiomeTheme;
use crate::player::Bullet;

/// `ThemeHolder.leafColor` relative to Jungle's baked `Bits::Leaf` color
/// `(0.2471, 0.5843, 0.5059)` so biome-tinted leaves match `Map.GetLeafColor()`.
pub fn leaf_tint_for_theme(theme: BiomeTheme) -> Color {
    let target = match theme {
        BiomeTheme::BurningJungle => Color::srgb(0.3922, 0.1765, 0.0863),
        BiomeTheme::Desert => Color::srgb(0.5843, 0.5471, 0.2471),
        BiomeTheme::Hell => Color::srgb(0.1912, 0.1398, 0.1167),
        _ => return Color::WHITE,
    };
    let base = LinearRgba::from(Color::srgb(0.2471, 0.5843, 0.5059));
    let dst = LinearRgba::from(target);
    Color::LinearRgba(LinearRgba::new(
        dst.red / base.red,
        dst.green / base.green,
        dst.blue / base.blue,
        1.0,
    ))
}

/// Leaf burst emitted by `TreeFoliage.Shake` (`EffectsController.CreateLeafBurst`).
#[derive(Clone, Copy, Debug)]
struct LeafBurst {
    pos: Vec2,
    count: usize,
    vel: Vec2,
    force: f32,
    tint: Color,
}

/// Swaying jungle/biome tree (`TreeFoliage.Shake` / `TreeFoliage.Update` +
/// `DamageableScenery`): pivots around its grounded trunk root when blasts or
/// bullets hit the canopy, shedding fluttering leaves up to `max_leaves` (30).
/// Note: in shipped `/Applications/Broforce.app`, all `CoconutSpawner.cocunutDummies`
/// arrays are empty/null so trees never spawn coconuts.
#[derive(Component, Clone, Copy, Debug)]
pub struct SwayingFoliage {
    pub base_pos: Vec2,
    pub pivot: Vec2,
    pub canopy: Vec2,
    pub z: f32,
    pub angle: f32,
    pub angle_vel: f32,
    pub delay: f32,
    pub pending_impulse: f32,
    pub bend_back_delay: f32,
    /// `TreeFoliage.totalLeaves` / `maxTotalLeaves` (`30` on leafy trees, `0` on Hell).
    pub total_leaves: i32,
    pub max_leaves: i32,
    pub leaf_tint: Color,
    /// `DamageableScenery.lastHitTime`.
    pub last_hit_time: f32,
    /// Pending `(x_diff_norm, y_diff_norm, force)` for delayed shockwave leaf burst.
    pending_leaf_burst: Option<(Vec2, f32)>,
}

impl SwayingFoliage {
    /// `DamageableScenery.xRadius` / `yRadius`.
    const CANOPY_RADIUS: f32 = 32.0;
    /// `DamageableScenery.speedAbsorbM` on `Leaves_Front`.
    const SPEED_ABSORB: f32 = 0.5;
    /// `DamageableScenery.hitDelay` / `randomExtraDelay` / `chanceToActuallyShake`.
    const HIT_DELAY: f32 = 0.33;
    const RANDOM_EXTRA_DELAY: f32 = 0.30;
    const SHAKE_CHANCE: f32 = 0.333;
    /// `TreeFoliage.leafSpawningRange`.
    const LEAF_RANGE: f32 = 20.0;

    pub fn new(sprite_pos: Vec2, pivot: Vec2, z: f32) -> Self {
        Self {
            base_pos: sprite_pos,
            pivot,
            canopy: sprite_pos,
            z,
            angle: 0.0,
            angle_vel: 0.0,
            delay: 0.0,
            pending_impulse: 0.0,
            bend_back_delay: 0.0,
            total_leaves: 0,
            max_leaves: 0,
            leaf_tint: Color::WHITE,
            last_hit_time: -1.0,
            pending_leaf_burst: None,
        }
    }

    /// `TreeFoliage` + `DamageableScenery` on biome `trees` prefabs.
    pub fn with_canopy(
        sprite_pos: Vec2,
        pivot: Vec2,
        z: f32,
        canopy: Vec2,
        max_leaves: i32,
        theme: BiomeTheme,
    ) -> Self {
        Self {
            canopy,
            total_leaves: max_leaves,
            max_leaves,
            leaf_tint: leaf_tint_for_theme(theme),
            ..Self::new(sprite_pos, pivot, z)
        }
    }

    /// `TreeFoliage.Shake` leaf shedding calculation (`TreeFoliage.cs:143-157`).
    fn shed_leaves(&mut self, diff_norm: Vec2, force: f32, rng: &mut u32) -> Option<LeafBurst> {
        if self.max_leaves <= 0 || self.total_leaves <= 0 {
            return None;
        }
        let rand_count = 5.0 + (next_unit(rng) * 6.0).floor();
        let base = 1 + (rand_count * (1.2 - diff_norm.x.abs())) as i32;
        let num = base * self.total_leaves / self.max_leaves;
        if num > 2 {
            self.total_leaves = (self.total_leaves - num).max(0);
        }
        if num <= 0 {
            return None;
        }
        let vx = (1.0 - diff_norm.x.abs()) * diff_norm.x.signum() * force * 0.6;
        let vy = force * 0.25 + (1.0 - diff_norm.y.abs()) * diff_norm.y.signum() * force * 0.4;
        Some(LeafBurst {
            pos: self.canopy,
            count: num as usize,
            vel: Vec2::new(vx, vy),
            force: force * 0.3,
            tint: self.leaf_tint,
        })
    }

    fn apply_blast(&mut self, blast_pos: Vec2, radius: f32, rng: &mut u32) -> Option<LeafBurst> {
        let max_range = (radius * 3.2).max(128.0);
        let delta = self.pivot - blast_pos;
        let dist = delta.length();
        if dist > max_range {
            return None;
        }
        let falloff = (1.0 - dist / max_range).clamp(0.0, 1.0);
        // Push crown away from the blast: positive angle = counter-clockwise (left),
        // negative angle = clockwise (right).
        let dir = if delta.x >= 0.0 { -1.0 } else { 1.0 };
        let impulse = dir * falloff * 2.4;
        let diff_norm = (delta / max_range).clamp(Vec2::splat(-1.0), Vec2::splat(1.0));
        let leaf_force = 100.0 * falloff.max(0.25);
        // `TreeFoliage.shockWaveInstantDistance = 48f`, `shockWaveTravelSpeed = 200f`.
        let instant_dist = 48.0;
        if dist <= instant_dist {
            self.angle_vel = (self.angle_vel + impulse).clamp(-3.2, 3.2);
            self.bend_back_delay = 0.15;
            self.shed_leaves(diff_norm, leaf_force, rng)
        } else {
            let travel_delay = (dist - instant_dist) / 200.0;
            if self.delay <= 0.0 || travel_delay < self.delay {
                self.delay = travel_delay;
                self.pending_impulse = impulse;
                self.pending_leaf_burst = Some((diff_norm, leaf_force));
            }
            None
        }
    }

    /// `DamageableScenery.Knock(xI, yI)` called from `Map.PassThroughScenery`
    /// (`Projectile.cs:511`).
    fn knock_by_projectile(&mut self, vel: Vec2, now: f32, rng: &mut u32) -> Option<LeafBurst> {
        if now - self.last_hit_time <= Self::HIT_DELAY {
            return None;
        }
        self.last_hit_time = now + next_unit(rng) * Self::RANDOM_EXTRA_DELAY;
        if next_unit(rng) >= Self::SHAKE_CHANCE {
            return None;
        }
        let speed = vel.x.abs() + vel.y.abs();
        if speed <= 1.0 {
            return None;
        }
        let diff_norm = vel / speed;
        let force = speed * Self::SPEED_ABSORB;
        let dir = if diff_norm.x >= 0.0 { -1.0 } else { 1.0 };
        let impulse = dir * (1.1 - diff_norm.x.abs()) * (force * 0.008).min(1.6);
        self.angle_vel = (self.angle_vel + impulse).clamp(-3.2, 3.2);
        self.bend_back_delay = 0.15;
        self.shed_leaves(diff_norm, force, rng)
    }
}

fn spawn_leaf_burst(
    commands: &mut Commands,
    sprites: &VfxSprites,
    burst: LeafBurst,
    active_debris: &mut usize,
    rng: &mut u32,
    seq: &mut u32,
) {
    let cells = Bits::Leaf.cells();
    if cells.is_empty() {
        return;
    }
    for i in 0..burst.count {
        if *active_debris >= MAX_DEBRIS {
            break;
        }
        *active_debris += 1;
        let bit = &cells[i % cells.len()];
        let ox = (next_unit(rng) * 2.0 - 1.0) * SwayingFoliage::LEAF_RANGE;
        let oy = (next_unit(rng) * 2.0 - 1.0) * SwayingFoliage::LEAF_RANGE;
        let vx = burst.vel.x + (next_unit(rng) * 2.0 - 1.0) * burst.force;
        let vy = burst.vel.y + (next_unit(rng) * 2.0 - 1.0) * burst.force;
        let at = (burst.pos + Vec2::new(ox, oy)).extend(next_z(seq, 1.3));
        throw_bit_tinted(
            commands,
            &sprites.bits,
            (Bits::Leaf, bit),
            at,
            Vec2::new(vx, vy),
            burst.tint,
            rng,
        );
    }
}

/// Runs `Map.ShakeTrees`, `Map.PassThroughScenery` (`DamageableScenery.Knock`),
/// and `TreeFoliage.Update` spring-damper + leaf-burst physics on all biome trees.
#[allow(clippy::too_many_arguments)]
pub fn update_swaying_foliage(
    mut commands: Commands,
    time: Res<Time>,
    cutscene: Option<Res<CutsceneState>>,
    sprites: Option<Res<VfxSprites>>,
    mut reader: MessageReader<VfxEvent>,
    bullets: Query<(&Transform, &Bullet), Without<SwayingFoliage>>,
    enemy_bullets: Query<(&Transform, &EnemyBullet), Without<SwayingFoliage>>,
    debris_q: Query<(), With<DebrisParticle>>,
    mut q: Query<(&mut SwayingFoliage, &mut Transform)>,
    mut rng: Local<u32>,
    mut seq: Local<u32>,
) {
    let mut blasts = Vec::new();
    for ev in reader.read() {
        match *ev {
            VfxEvent::Explosion { pos, radius } => blasts.push((pos, radius)),
            VfxEvent::NoisyExplosion { pos, radius } => blasts.push((pos, radius.max(48.0))),
            _ => {}
        }
    }
    if cutscene.is_some_and(|c| c.active) {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, MAX_DT);
    let now = time.elapsed_secs();
    let projectiles: Vec<(Vec2, Vec2)> = bullets
        .iter()
        .map(|(tf, b)| (tf.translation.truncate(), b.vel))
        .chain(
            enemy_bullets
                .iter()
                .map(|(tf, b)| (tf.translation.truncate(), b.vel)),
        )
        .filter(|(_, vel)| vel.length_squared() > 1.0)
        .collect();
    let mut active_debris = debris_q.iter().count();
    let mut bursts = Vec::new();

    for (mut sway, mut tf) in &mut q {
        for &(bpos, bradius) in &blasts {
            if let Some(burst) = sway.apply_blast(bpos, bradius, &mut rng) {
                bursts.push(burst);
            }
        }
        if sway.max_leaves > 0 && !projectiles.is_empty() {
            for &(ppos, pvel) in &projectiles {
                if (sway.canopy.x - ppos.x).abs() <= SwayingFoliage::CANOPY_RADIUS
                    && (sway.canopy.y - ppos.y).abs() <= SwayingFoliage::CANOPY_RADIUS
                    && let Some(burst) = sway.knock_by_projectile(pvel, now, &mut rng)
                {
                    bursts.push(burst);
                    break;
                }
            }
        }
        if sway.delay > 0.0 {
            sway.delay -= dt;
            if sway.delay <= 0.0 {
                sway.angle_vel = (sway.angle_vel + sway.pending_impulse).clamp(-3.2, 3.2);
                sway.pending_impulse = 0.0;
                sway.bend_back_delay = 0.15;
                if let Some((diff_norm, force)) = sway.pending_leaf_burst.take()
                    && let Some(burst) = sway.shed_leaves(diff_norm, force, &mut rng)
                {
                    bursts.push(burst);
                }
            }
        }
        if sway.angle.abs() < 0.001 && sway.angle_vel.abs() < 0.001 {
            if sway.angle != 0.0 {
                sway.angle = 0.0;
                sway.angle_vel = 0.0;
                tf.translation = sway.base_pos.extend(sway.z);
                tf.rotation = Quat::IDENTITY;
            }
            continue;
        }
        sway.angle = (sway.angle + sway.angle_vel * dt).clamp(-0.42, 0.42);
        if sway.bend_back_delay > 0.0 {
            sway.bend_back_delay = (sway.bend_back_delay - dt).max(0.0);
        } else {
            // `TreeFoliage.Update`: spring restoring torque `180 * angle` (scaled to radians: 42).
            sway.angle_vel -= sway.angle * 42.0 * dt;
        }
        sway.angle_vel *= (1.0 - 5.5 * dt).max(0.0);
        let rel = sway.base_pos - sway.pivot;
        let rot = Quat::from_rotation_z(sway.angle);
        let rotated = (rot * rel.extend(0.0)).truncate() + sway.pivot;
        tf.translation = rotated.extend(sway.z);
        tf.rotation = rot;
    }

    if let Some(sprites) = sprites.as_deref() {
        for burst in bursts {
            spawn_leaf_burst(
                &mut commands,
                sprites,
                burst,
                &mut active_debris,
                &mut rng,
                &mut seq,
            );
        }
    }
}
