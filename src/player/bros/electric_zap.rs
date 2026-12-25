//! Shared `ElectricZap` lightning-arc visual (`ElectricZap.cs` /
//! `ElectricZapLineElement.cs`) used by Broden and Brolander.

use bevy::prelude::*;

use crate::vfx::{VfxEvent, emit_vfx};

use super::super::{ActiveBroDef, MAX_DT, PlayerFeedback, Z_BULLET};

/// Maximum sideways node jitter in pixels (`ElectricZap.MaxDeviation`).
pub const MAX_DEVIATION: f32 = 2.0;
/// Total arc lifetime in seconds (`ElectricZap.MaxLife`).
#[allow(dead_code)]
pub const MAX_LIFE: f32 = 0.15;

/// Brolander chain-lightning reposition cadence (`0.04..0.07 s`).
#[allow(dead_code)]
pub const BROLANDER_ZAP: ZapStyle = ZapStyle {
    reposition: (0.04, 0.07),
};

/// Broden chain-lightning reposition cadence (`0.03..0.033 s`).
#[allow(dead_code)]
pub const BRODEN_ZAP: ZapStyle = ZapStyle {
    reposition: (0.03, 0.033),
};

/// Reposition timing range `(min_secs, max_secs)` for an [`ElectricZap`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ZapStyle {
    pub reposition: (f32, f32),
}

/// Active jagged lightning arc composed of rotated child line-segment sprites.
#[derive(Component, Debug, Clone)]
pub struct ElectricZap {
    pub from: Vec2,
    pub to: Vec2,
    pub style: ZapStyle,
    pub life: f32,
    pub max_life: f32,
    pub redraw_timer: f32,
    pub rng: u32,
    pub nodes: Vec<Vec2>,
    pub segments: Vec<Entity>,
    pub emitted_sparks: bool,
}

fn next_unit(seed: &mut u32) -> f32 {
    if *seed == 0 {
        *seed = 0x5A41_5031;
    }
    *seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    ((*seed >> 8) as f32) / ((1u32 << 24) as f32)
}

fn next_range(seed: &mut u32, lo: f32, hi: f32) -> f32 {
    if hi <= lo {
        lo
    } else {
        lo + next_unit(seed) * (hi - lo)
    }
}

#[allow(dead_code)]
fn build_nodes(from: Vec2, to: Vec2, rng: &mut u32) -> Vec<Vec2> {
    let delta = to - from;
    let dist = delta.length();
    let count = ((dist * 0.25) as usize).clamp(2, 24);
    let dir = delta.normalize_or_zero();
    let perp = Vec2::new(-dir.y, dir.x);
    let mut nodes = Vec::with_capacity(count + 1);
    nodes.push(Vec2::ZERO);
    for i in 1..count {
        let t = i as f32 / count as f32;
        let jitter = next_range(rng, -MAX_DEVIATION, MAX_DEVIATION);
        nodes.push(delta * t + perp * jitter);
    }
    nodes.push(delta);
    nodes
}

fn segment_transform(a: Vec2, b: Vec2, index: usize) -> (Transform, f32) {
    let diff = b - a;
    let len = diff.length().max(1.0);
    let mid = (a + b) * 0.5;
    let ang = diff.y.atan2(diff.x);
    (
        Transform {
            translation: Vec3::new(mid.x, mid.y, (index as f32) * 1e-3),
            rotation: Quat::from_rotation_z(ang),
            scale: Vec3::ONE,
        },
        len + 1.0,
    )
}

/// Spawns a jagged [`ElectricZap`] arc from `from` to `to` with deterministic
/// jitter seeded by `seed`.
#[allow(dead_code)]
pub fn spawn_zap(
    commands: &mut Commands,
    from: Vec2,
    to: Vec2,
    style: ZapStyle,
    seed: u32,
) -> Entity {
    let mut rng = if seed == 0 { 0x5A41_5031 } else { seed };
    let nodes = build_nodes(from, to, &mut rng);
    let redraw_timer = next_range(&mut rng, style.reposition.0, style.reposition.1);
    let mut segments = Vec::with_capacity(nodes.len().saturating_sub(1));

    let root = commands
        .spawn((
            Transform::from_xyz(from.x, from.y, Z_BULLET + 0.5),
            Visibility::Inherited,
        ))
        .with_children(|parent| {
            for i in 0..nodes.len().saturating_sub(1) {
                let (tf, width) = segment_transform(nodes[i], nodes[i + 1], i);
                let seg = parent
                    .spawn((
                        Sprite {
                            color: Color::srgba(0.68, 0.94, 1.0, 0.95),
                            custom_size: Some(Vec2::new(width, 2.0)),
                            ..default()
                        },
                        tf,
                    ))
                    .id();
                segments.push(seg);
            }
        })
        .id();

    commands.entity(root).insert(ElectricZap {
        from,
        to,
        style,
        life: MAX_LIFE,
        max_life: MAX_LIFE,
        redraw_timer,
        rng,
        nodes,
        segments,
        emitted_sparks: false,
    });
    root
}

/// Advances [`ElectricZap`] lifetimes, repositions lightning nodes on each
/// cadence tick, and despawns expired arcs.
pub fn update_electric_zaps(
    mut commands: Commands,
    time: Res<Time>,
    active_bro: Option<Res<ActiveBroDef>>,
    mut fb: PlayerFeedback,
    mut zaps: Query<(Entity, &mut ElectricZap)>,
    mut seg_q: Query<(&mut Transform, &mut Sprite), Without<ElectricZap>>,
) {
    if active_bro
        .as_deref()
        .is_some_and(|a| !matches!(a.0.id, 30 | 31))
    {
        for (entity, _) in &zaps {
            commands.entity(entity).try_despawn();
        }
        return;
    }
    if fb.cutscene.as_deref().is_some_and(|c| c.active)
        || fb.fail.as_deref().is_some_and(|f| f.active)
        || fb.hitstop.as_deref().is_some_and(|h| h.active())
    {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, MAX_DT);

    for (entity, mut zap) in &mut zaps {
        if !zap.emitted_sparks {
            zap.emitted_sparks = true;
            emit_vfx(&mut fb.vfx, VfxEvent::ElectricSparks { pos: zap.to });
            emit_vfx(&mut fb.vfx, VfxEvent::WhitePop { pos: zap.to });
        }
        zap.life -= dt;
        if zap.life <= 0.0 {
            commands.entity(entity).try_despawn();
            continue;
        }
        zap.redraw_timer -= dt;
        let mut repositioned = false;
        if zap.redraw_timer <= 0.0 {
            let (lo, hi) = zap.style.reposition;
            let interval = next_range(&mut zap.rng, lo, hi);
            zap.redraw_timer += interval.max(0.01);
            let delta = zap.to - zap.from;
            let dir = delta.normalize_or_zero();
            let perp = Vec2::new(-dir.y, dir.x);
            let count = zap.nodes.len();
            if count > 2 {
                let last = count - 1;
                let mut rng = zap.rng;
                for (i, node) in zap.nodes.iter_mut().enumerate().take(last).skip(1) {
                    let t = i as f32 / last as f32;
                    let jitter = next_range(&mut rng, -MAX_DEVIATION, MAX_DEVIATION);
                    *node = delta * t + perp * jitter;
                }
                zap.rng = rng;
                repositioned = true;
            }
        }
        let alpha = (zap.life / (zap.max_life * 0.4).max(0.01)).clamp(0.0, 1.0);
        for (i, &seg) in zap.segments.iter().enumerate() {
            if let Ok((mut tf, mut sprite)) = seg_q.get_mut(seg) {
                if repositioned && i + 1 < zap.nodes.len() {
                    let (new_tf, width) = segment_transform(zap.nodes[i], zap.nodes[i + 1], i);
                    *tf = new_tf;
                    sprite.custom_size = Some(Vec2::new(width, 2.0));
                }
                sprite.color = Color::srgba(0.68, 0.94, 1.0, alpha * 0.95);
            }
        }
    }
}
