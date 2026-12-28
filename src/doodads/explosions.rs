//! Blasts, and what is left of the blocks.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use super::cages::{CAGE_HALF, Cage, Rescue, break_cage};
use super::corpses::{MookCorpse, fell_mook};
use super::fire::FirePatch;
use super::mook_kinds::MookKind;
use super::mooks::{Mook, MookExtra};
use super::pulses::disarm_shield;
use super::pure_evil::{PureEvil, SatanAi};
use super::thrown_mooks::ThrownMook;
use super::{DoodadSprites, feet_of};
use crate::acid;
use crate::audio::{Sfx, emit_sfx};
use crate::beheading::Victim;
use crate::boomer::Bursting;
use crate::gore;
use crate::parallax::TILE;
use crate::terrain::TerrainGrid;
use crate::undead_bomber::Fuse;
use crate::vfx::{BlockDebrisKind, VfxEvent, emit_vfx};

/// Range of a blast that only knocks, in ranges of its damage.
const KNOCK_RANGE: f32 = 1.3;

/// `Map.ExplodeUnits`.
struct Blast {
    pos: Vec2,
    range: f32,
    force: f32,
    /// `yI`: it grows with every unit near the middle.
    lift: f32,
}

impl Blast {
    fn new(pos: Vec2, (range, force): (f32, f32)) -> Self {
        Self {
            pos,
            range,
            force,
            lift: 300.0,
        }
    }

    /// The distance to a unit, and the force that throws it.
    fn strike(&mut self, feet: Vec2, kind: MookKind) -> (f32, Vec2) {
        let mut way = feet + Vec2::new(0.0, kind.unit_size().y * 0.5) - self.pos;
        let dist = way.length();
        if dist <= self.range && way.x.abs() < self.range * 0.4 {
            way.x *= 0.66;
            self.lift *= 1.5;
        }
        let force = way / dist.max(1.0) * self.force + Vec2::new(0.0, self.lift);
        (dist, force)
    }
}

/// The blasts that are more than fire and splinters.
#[derive(SystemParam)]
pub struct OtherBlasts<'w, 's> {
    time: Option<Res<'w, Time>>,
    noisy: Option<ResMut<'w, Messages<crate::player::NoisyExplosion>>>,
    acid: Option<MessageReader<'w, 's, crate::player::AcidExplosion>>,
    pipes: Option<MessageReader<'w, 's, crate::player::PipeBlast>>,
}

/// `MapController.DamageGround` of the weakest rockets and grenades.
const LEAST_DIG: i32 = 10;

#[derive(Clone, Copy, PartialEq)]
enum BlastKind {
    Plain,
    Noisy,
    Acid,
}

/// `Block.EffectsDestroyed` / `BridgeBlock.EffectsDestroyed`: every destroyed
/// block emits its own 24-25 particle dirt/stone/wood shower.
pub(crate) fn show_debris(
    destroyed: &[((usize, usize), u8)],
    origin: Vec2,
    sfx: &mut Option<ResMut<Messages<Sfx>>>,
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
) {
    let debris_of = |raw| match raw {
        4 | 5 | 18 | 26 | 36 | 40 | 61 => BlockDebrisKind::Wood,
        2 | 3 | 8 | 12 | 21 | 28 | 34 | 48 | 50 | 53 | 59 | 78 => BlockDebrisKind::Stone,
        _ => BlockDebrisKind::Dirt,
    };
    for &((col, row), raw) in destroyed {
        let debris = VfxEvent::BlockDestroyed {
            pos: Vec2::new(col as f32, row as f32) * TILE,
            kind: debris_of(raw),
            blast_origin: origin,
        };
        emit_vfx(vfx, debris);
    }
    for (kind, sound) in [
        (BlockDebrisKind::Dirt, Sfx::TileBreakDirt),
        (BlockDebrisKind::Stone, Sfx::TileBreakStone),
        (BlockDebrisKind::Wood, Sfx::TileBreakWood),
    ] {
        if destroyed.iter().any(|&(_, raw)| debris_of(raw) == kind) {
            emit_sfx(sfx, sound);
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn apply_explosions(
    mut commands: Commands,
    mut events: MessageReader<crate::player::Explosion>,
    mut others: OtherBlasts,
    mut grid: ResMut<TerrainGrid>,
    mut terrain_hp: Option<ResMut<crate::terrain::TerrainHealth>>,
    sprites: Option<Res<DoodadSprites>>,
    mut dirty: ResMut<crate::terrain::TerrainDirty>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mut cages: Query<
        (&mut Cage, &Transform, &mut Visibility),
        (Without<Mook>, Without<PureEvil>, Without<Rescue>),
    >,
    mut rescues: Query<&mut Rescue>,
    mut mooks: Query<
        (Entity, &mut Mook, Option<&mut MookExtra>, &Transform),
        (Without<PureEvil>, Without<MookCorpse>),
    >,
    mut evils: Query<
        (Entity, &mut PureEvil, Option<&mut SatanAi>, &Transform),
        (Without<Mook>, Without<MookCorpse>),
    >,
    mut corpses: Query<
        (
            Entity,
            &mut MookCorpse,
            &Transform,
            Option<&mut Fuse>,
            Option<&mut Bursting>,
        ),
        (
            Without<Mook>,
            Without<PureEvil>,
            Without<Cage>,
            Without<Rescue>,
        ),
    >,
) {
    let plain = |b: crate::player::Explosion, kind| {
        let knock = (b.radius * KNOCK_RANGE, 200.0);
        (b, kind, (b.pos, b.radius, b.damage.max(LEAST_DIG)), knock)
    };
    let mut all_booms: Vec<_> = events.read().map(|&b| plain(b, BlastKind::Plain)).collect();
    if let Some(nb) = others.noisy.as_deref_mut() {
        all_booms.extend(nb.drain().map(|b| plain(b.0, BlastKind::Noisy)));
    }
    if let Some(blasts) = others.acid.as_mut() {
        let acid = |b: &crate::player::AcidExplosion| (b.blast, BlastKind::Acid, b.ground, b.knock);
        all_booms.extend(blasts.read().map(acid));
    }
    if let Some(blasts) = others.pipes.as_mut() {
        // `PipeBlock.Explode`.
        all_booms.extend(blasts.read().map(|&crate::player::PipeBlast(at)| {
            let blast = crate::player::Explosion {
                pos: at - Vec2::new(0.0, 4.0),
                radius: 30.0,
                damage: 13,
            };
            (blast, BlastKind::Plain, (at, 20.0, 5), (40.0, 200.0))
        }));
    }
    let seconds = others.time.as_deref().map_or(0.0, |t| t.elapsed_secs());
    for (boom, kind_of_blast, (ground, range, dig), knock) in all_booms {
        let is_noisy = kind_of_blast == BlastKind::Noisy;
        let is_acid = kind_of_blast == BlastKind::Acid;
        let (pos, radius) = (boom.pos, boom.radius);
        let look = match kind_of_blast {
            BlastKind::Plain => Some(VfxEvent::Explosion { pos, radius }),
            BlastKind::Noisy => Some(VfxEvent::NoisyExplosion { pos, radius }),
            // Each of them looks different.
            BlastKind::Acid => None,
        };
        if let Some(look) = look {
            emit_sfx(&mut sfx, Sfx::Explosion);
            emit_vfx(&mut vfx, look);
        }
        if is_noisy {
            // `NoisyCricket.MakeEffects`: `BurnUnitsAround(..., range * 1.4, setGroundAlight: true)`.
            commands.spawn((
                FirePatch::new(1.8, 1),
                Transform::from_xyz(boom.pos.x, boom.pos.y, 0.0),
            ));
        }
        let destroyed = terrain_hp.as_deref_mut().map_or_else(Vec::new, |hp| {
            crate::terrain::blast_ground(&mut grid, hp, ground, range, dig)
        });
        if !destroyed.is_empty() {
            dirty.0 = true;
            show_debris(&destroyed, boom.pos, &mut sfx, &mut vfx);
        }
        for (mut cage, tf, mut vis) in &mut cages {
            // `MapController.DamageGround` strikes them as any other block.
            let gap = (tf.translation.truncate() - ground).abs() - CAGE_HALF;
            if !cage.broken && gap.max(Vec2::ZERO).length() <= range * 0.5 {
                break_cage(&mut commands, &mut cage, &mut vis, &mut rescues);
                emit_sfx(&mut sfx, Sfx::TileBreakWood);
                emit_vfx(
                    &mut vfx,
                    VfxEvent::CageDebris {
                        pos: tf.translation.truncate(),
                    },
                );
            }
        }
        let mut blast = Blast::new(boom.pos, knock);
        for (entity, mut mook, mut extra, tf) in &mut mooks {
            if !mook.alive {
                continue;
            }
            let mpos = tf.translation.truncate();
            let kind = extra.as_deref().map(|e| e.kind).unwrap_or_default();
            let feet = feet_of(tf, kind.frame_dims().2);
            let (dist, force) = blast.strike(feet, kind);
            let away = if mpos.x >= boom.pos.x { 1.0 } else { -1.0 };
            let can_tumble = extra.as_deref().is_none_or(MookExtra::tumbles);
            if dist <= boom.radius {
                if let Some(ex) = extra.as_deref_mut()
                    && ex.has_shield
                {
                    // `MookRiotShield.Damage`: it saves him from the front.
                    disarm_shield(&mut mook, ex, mpos, &mut sfx, &mut vfx);
                    if ex.panic <= 0.0 && away != mook.facing {
                        ex.panic = 1.4;
                        ex.panic_dir = away;
                        emit_sfx(&mut sfx, Sfx::MookPanic);
                        continue;
                    }
                }
                if is_acid
                    && !kind.is_alien()
                    && let Some(ex) = extra.as_deref_mut()
                {
                    let enemy = (entity, &mut *mook, ex, tf);
                    let seed = seconds + mpos.x;
                    let sprites = sprites.as_deref();
                    acid::cover_enemy(&mut commands, sprites, &mut vfx, enemy, force, seed);
                    continue;
                }
                let left = extra.as_deref().map_or(1, |e| e.hp) - boom.damage;
                if left > 0 {
                    if let Some(ex) = extra.as_deref_mut() {
                        ex.hp = left;
                    }
                    if can_tumble {
                        commands.entity(entity).insert(ThrownMook::knocked());
                    }
                    emit_sfx(&mut sfx, Sfx::GibSplat);
                    continue;
                }
                mook.alive = false;
                if let Some(para) = extra.as_deref_mut().and_then(|e| e.parachute.take()) {
                    commands.entity(para).try_despawn();
                }
                let sprites = sprites.as_deref();
                let rises = Some(left);
                fell_mook(
                    &mut commands,
                    sprites,
                    mpos,
                    force,
                    mook.facing,
                    Victim::of(extra.as_deref()),
                    rises,
                );
                commands.entity(entity).try_despawn();
                commands.entity(mook.gun).try_despawn();
                emit_sfx(&mut sfx, kind.voice(Sfx::MookDeath));
                emit_sfx(&mut sfx, Sfx::GibSplat);
                gore::bleed(&mut vfx, kind, feet, gore::thrown_by(force));
            } else if dist <= if is_acid { knock.0 } else { boom.radius * 2.0 }
                && let Some(ex) = extra.as_deref_mut()
            {
                // Shockwave outside lethal radius panics (and ignites close) Mooks!
                let was_panicked = ex.panic > 0.0 || ex.burning > 0.0;
                ex.panic = ex.panic.max(2.4);
                ex.panic_dir = away;
                if !is_acid && (boom.radius >= 32.0 || is_noisy) && dist <= boom.radius * 1.45 {
                    ex.burning = ex.burning.max(2.2);
                }
                if !was_panicked {
                    emit_sfx(&mut sfx, ex.kind.voice(Sfx::MookPanic));
                }
                emit_vfx(
                    &mut vfx,
                    VfxEvent::AlertBubble {
                        pos: mpos + Vec2::new(0.0, 14.0),
                    },
                );
                if dist <= knock.0 {
                    // `Unit.Knock`, and that of the heavy ones.
                    let weight = if kind.is_heavy() || kind == MookKind::AlienBrute {
                        Vec2::new(0.05, 0.2)
                    } else {
                        Vec2::ONE
                    };
                    mook.vel = force.min(Vec2::new(f32::MAX, 400.0)) * weight;
                    mook.grounded = false;
                    if can_tumble {
                        if ex.has_shield {
                            disarm_shield(&mut mook, ex, mpos, &mut sfx, &mut vfx);
                        }
                        commands.entity(entity).insert(ThrownMook::knocked());
                    }
                }
                if is_acid && !kind.is_alien() {
                    let enemy = (entity, &mut *mook, ex, tf);
                    let seed = seconds + mpos.x;
                    let sprites = sprites.as_deref();
                    acid::cover_enemy(&mut commands, sprites, &mut vfx, enemy, force, seed);
                }
            }
        }
        for (body, mut corpse, ctf, fuse, bursting) in &mut corpses {
            let feet = corpse.feet(ctf);
            let (dist, force) = blast.strike(feet, corpse.kind);
            if dist > knock.0 {
                continue;
            }
            let hits = dist <= boom.radius;
            if is_acid && !corpse.kind.is_alien() {
                acid::cover_body(
                    &mut commands,
                    body,
                    &mut corpse,
                    seconds + ctf.translation.x,
                );
                if hits {
                    continue;
                }
            }
            if hits {
                corpse.hp -= boom.damage;
                if let Some(mut fuse) = fuse {
                    fuse.cut();
                    continue;
                }
                if let Some(mut bursting) = bursting {
                    bursting.hurt(boom.damage);
                    continue;
                }
                emit_sfx(&mut sfx, Sfx::GibSplat);
            }
            corpse.vel = gore::thrown_by(force);
            if !hits {
                // `Unit.Knock` before `Death`.
                corpse.vel.x += force.x * 0.5;
            }
            (corpse.blow, corpse.grounded, corpse.time) = (force, false, 0.0);
            gore::bleed(&mut vfx, corpse.kind, feet, corpse.vel);
        }
        for (entity, mut evil, sai, tf) in &mut evils {
            if !evil.alive || sai.is_some_and(|s| s.invuln > 0.0) {
                continue;
            }
            if tf.translation.truncate().distance(boom.pos) <= boom.radius {
                evil.health -= boom.damage;
                if evil.health <= 0 {
                    evil.alive = false;
                    commands.entity(entity).try_despawn();
                    emit_sfx(&mut sfx, Sfx::SatanDeath);
                    emit_sfx(&mut sfx, Sfx::GibSplat);
                    let pos = tf.translation.truncate();
                    emit_vfx(
                        &mut vfx,
                        VfxEvent::GibSplat {
                            pos,
                            vel: (pos - boom.pos).normalize_or_zero() * 140.0,
                        },
                    );
                    emit_vfx(&mut vfx, VfxEvent::EvilSpunk { pos, count: 8 });
                }
            }
        }
    }
}
