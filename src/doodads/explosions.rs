//! Blasts, and what is left of the blocks.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use super::corpses::{MookCorpse, fell_mook};
use super::fire::{Blaze, FirePatch};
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
use crate::extraction::ExtractionState;
use crate::gore;
use crate::parallax::TILE;
use crate::player::parachute::{Parachute, knock_hero};
use crate::player::{
    AcidExplosion, ActiveBroDef, ActiveSpecialBuffs, Explosion, GRENADE_FORCE, GrenadeBlast,
    HeroThrow, NoisyExplosion, PipeBlast, Player, PlayerIntro, PlayerLife, SPRITE_OFFSET_Y,
};
use crate::terrain::TerrainGrid;
use crate::undead_bomber::Fuse;
use crate::vfx::{BlockDebrisKind, VfxEvent, emit_vfx};

/// Range of a blast that only knocks, in ranges of its damage.
const KNOCK_RANGE: f32 = 1.3;

/// `Map.ExplodeUnits`.
struct Blast {
    pos: Vec2,
    range: f32,
    /// `killRange`.
    kill: f32,
    force: f32,
    /// `yI`: it grows with every unit near the middle.
    lift: f32,
}

impl Blast {
    /// The distance to a unit, and the force that throws it.
    fn strike(&mut self, feet: Vec2, kind: MookKind) -> (f32, Vec2) {
        let mut way = feet + Vec2::new(0.0, kind.unit_size().y * 0.5) - self.pos;
        let dist = way.length();
        let is_hurt = dist <= self.kill;
        if is_hurt && way.x.abs() < self.range * 0.4 {
            way.x *= 0.66;
            self.lift *= 1.5;
        }
        let least = if is_hurt { 1.0 } else { 65.0 };
        let force = way / dist.max(least) * self.force + Vec2::new(0.0, self.lift);
        (dist, force)
    }
}

/// The blasts that are more than fire and splinters.
#[derive(SystemParam)]
pub struct OtherBlasts<'w, 's> {
    time: Option<Res<'w, Time>>,
    noisy: Option<MessageReader<'w, 's, NoisyExplosion>>,
    acid: Option<MessageReader<'w, 's, AcidExplosion>>,
    pipes: Option<MessageReader<'w, 's, PipeBlast>>,
    grenades: Option<MessageReader<'w, 's, GrenadeBlast>>,
}

/// `MapController.DamageGround` of the weakest rockets and grenades.
const LEAST_DIG: i32 = 10;

#[derive(Clone, Copy, PartialEq)]
enum BlastKind {
    Plain,
    Noisy,
    Acid,
    Grenade(GrenadeBlast),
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
        4 | 5 | 18 | 26 | 40 | 61 => BlockDebrisKind::Wood,
        2 | 3 | 8 | 12 | 21 | 28 | 34 | 50 | 59 | 78 => BlockDebrisKind::Stone,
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

/// The two of `PipeBlock.Explode`, at once and from the same place.
const PIPE_THROW: HeroThrow = HeroThrow::new(40.0, 400.0, 600.0);

/// `Map.ExplodeUnits` and the heroes whom it does not hurt.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn throw_heroes_up(
    mut booms: MessageReader<Explosion>,
    mut noisy: Option<MessageReader<NoisyExplosion>>,
    mut acid: Option<MessageReader<AcidExplosion>>,
    mut pipes: Option<MessageReader<PipeBlast>>,
    extraction: Option<Res<ExtractionState>>,
    bro: Option<Res<ActiveBroDef>>,
    mut buffs: Option<ResMut<ActiveSpecialBuffs>>,
    mut heroes: Query<(
        &Transform,
        &mut Player,
        &mut Parachute,
        Option<&PlayerIntro>,
        Option<&mut PlayerLife>,
    )>,
) {
    let mut throws: Vec<_> = booms.read().map(|b| (b.pos, b.throw)).collect();
    if let Some(noisy) = &mut noisy {
        throws.extend(noisy.read().map(|b| (b.0.pos, b.0.throw)));
    }
    if let Some(acid) = &mut acid {
        throws.extend(acid.read().map(|b| (b.blast.pos, b.blast.throw)));
    }
    if let Some(pipes) = &mut pipes {
        let middle = |b: &PipeBlast| b.0 - Vec2::new(0.0, 4.0);
        throws.extend(pipes.read().map(|b| (middle(b), PIPE_THROW)));
    }
    let is_away = extraction.is_some_and(|e| e.is_boarded())
        || (buffs.as_deref()).is_some_and(|b| b.tank_bro.piloting.is_some());
    for (pos, throw) in throws {
        for (tf, mut hero, mut chute, intro, mut life) in &mut heroes {
            let is_safe = life.as_deref().is_some_and(|l| l.dead || l.invuln > 0.0);
            if is_away || is_safe || intro.is_some_and(|intro| intro.pending) {
                continue;
            }
            if let Some(force) = throw.force_on(pos, feet_of(tf, SPRITE_OFFSET_Y)) {
                let (buffs, life) = (buffs.as_deref_mut(), life.as_deref_mut());
                knock_hero(&mut hero, &mut chute, bro.as_deref(), buffs, life, force);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn apply_explosions(
    mut commands: Commands,
    mut events: MessageReader<Explosion>,
    mut others: OtherBlasts,
    mut grid: ResMut<TerrainGrid>,
    mut terrain_hp: Option<ResMut<crate::terrain::TerrainHealth>>,
    sprites: Option<Res<DoodadSprites>>,
    mut dirty: ResMut<crate::terrain::TerrainDirty>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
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
        (Without<Mook>, Without<PureEvil>),
    >,
) {
    let plain = |b: Explosion, kind| {
        let knock = (b.radius * KNOCK_RANGE, 200.0);
        (b, kind, (b.pos, b.radius, b.damage.max(LEAST_DIG)), knock)
    };
    let grenades: Vec<GrenadeBlast> = (others.grenades.iter_mut())
        .flat_map(|blasts| blasts.read().copied())
        .collect();
    let mut all_booms: Vec<_> = (events.read())
        .map(|&b| {
            let Some(&grenade) = grenades.iter().find(|grenade| grenade.pos == b.pos) else {
                return plain(b, BlastKind::Plain);
            };
            let reach = b.radius * if grenade.is_evil { 1.5 } else { KNOCK_RANGE };
            let ground = (b.pos, b.radius, b.damage);
            (
                b,
                BlastKind::Grenade(grenade),
                ground,
                (reach, GRENADE_FORCE),
            )
        })
        .collect();
    if let Some(nb) = others.noisy.as_mut() {
        all_booms.extend(nb.read().map(|b| plain(b.0, BlastKind::Noisy)));
    }
    if let Some(blasts) = others.acid.as_mut() {
        let acid = |b: &AcidExplosion| (b.blast, BlastKind::Acid, b.ground, b.knock);
        all_booms.extend(blasts.read().map(acid));
    }
    if let Some(blasts) = others.pipes.as_mut() {
        // `PipeBlock.Explode`.
        all_booms.extend(blasts.read().map(|&PipeBlast(at)| {
            let blast = Explosion {
                pos: at - Vec2::new(0.0, 4.0),
                radius: 30.0,
                damage: 13,
                ..default()
            };
            (blast, BlastKind::Plain, (at, 20.0, 5), (40.0, 200.0))
        }));
    }
    let seconds = others.time.as_deref().map_or(0.0, |t| t.elapsed_secs());
    for (boom, kind_of_blast, (ground, range, dig), knock) in all_booms {
        let is_noisy = kind_of_blast == BlastKind::Noisy;
        let is_acid = kind_of_blast == BlastKind::Acid;
        let grenade = match kind_of_blast {
            BlastKind::Grenade(grenade) => Some(grenade),
            _ => None,
        };
        let is_evil = grenade.is_some_and(|grenade| grenade.is_evil);
        let (pos, radius) = (boom.pos, boom.radius);
        let look = match kind_of_blast {
            BlastKind::Plain | BlastKind::Grenade(_) => Some(VfxEvent::Explosion { pos, radius }),
            BlastKind::Noisy => Some(VfxEvent::NoisyExplosion { pos, radius }),
            // Each of them looks different.
            BlastKind::Acid => None,
        };
        if let Some(look) = look {
            // The grenade of an enemy has a sound of its own.
            if !is_evil {
                emit_sfx(&mut sfx, Sfx::Explosion);
            }
            emit_vfx(&mut vfx, look);
        }
        if is_noisy {
            // `NoisyCricket.MakeEffects`: `BurnUnitsAround(..., range * 1.4, setGroundAlight: true)`.
            commands.spawn(Blaze::new(radius * 1.4, 1).at(pos));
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
        // The damage of the second `Map.ExplodeUnits` of an enemy's grenade reaches farther.
        let reach = radius * if is_evil { 1.33 } else { 1.0 };
        let is_twice = |dist: f32| is_evil && dist <= radius;
        let damage_at = |dist: f32| boom.damage * if is_twice(dist) { 2 } else { 1 };
        let mut blast = Blast {
            pos,
            range: knock.0,
            kill: reach,
            force: knock.1,
            lift: grenade.map_or(300.0, |grenade| grenade.lift),
        };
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
            if dist <= reach {
                if let Some(ex) = extra.as_deref_mut()
                    && ex.has_shield
                {
                    // `MookRiotShield.Damage`: it saves him from the front, but only once.
                    disarm_shield(&mut mook, ex, mpos, &mut sfx, &mut vfx);
                    if ex.panic <= 0.0 && away != mook.facing && !is_twice(dist) {
                        ex.mind.panic(false);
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
                let left = extra.as_deref().map_or(1, |e| e.hp) - damage_at(dist);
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
            } else if dist <= knock.0
                && let Some(ex) = extra.as_deref_mut()
            {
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
            let hits = dist <= reach;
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
                corpse.hp -= damage_at(dist);
                if let Some(mut fuse) = fuse {
                    fuse.cut();
                    continue;
                }
                if let Some(mut bursting) = bursting {
                    bursting.hurt(damage_at(dist));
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
            let dist = tf.translation.truncate().distance(boom.pos);
            if dist <= reach {
                evil.health -= damage_at(dist);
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
