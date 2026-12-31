//! Blasts, and what is left of the blocks.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use super::corpses::{MookCorpse, fell_mook};
use super::fire::{Blaze, set_alight};
use super::mook_kinds::MookKind;
use super::mooks::{Mook, MookExtra};
use super::pulses::disarm_shield;
use super::pure_evil::{PureEvil, SatanAi};
use super::shocks::{MOST_SHIELD_DAMAGE, passes_shield, show_shock};
use super::thrown_mooks::ThrownMook;
use super::{DoodadSprites, feet_of};
use crate::acid;
use crate::audio::{Sfx, emit_sfx};
use crate::beheading::Victim;
use crate::boomer::Bursting;
use crate::coop::{CoopArt, PlayerSlot};
use crate::extraction::ExtractionState;
use crate::gore;
use crate::parallax::TILE;
use crate::player::parachute::{Parachute, knock_hero};
use crate::player::{
    AcidExplosion, ActiveBroDef, ActiveSpecialBuffs, CoopBuffs, Explosion, GrenadeBlast,
    NoisyExplosion, PipeBlast, Player, PlayerIntro, PlayerLife, SPRITE_OFFSET_Y, UnitBlast,
    WreckBlast,
};
use crate::terrain::TerrainGrid;
use crate::vfx::{BlockDebrisKind, VfxEvent, emit_vfx};

/// `Map.ExplodeUnits` and the enemies.
struct Blast {
    pos: Vec2,
    /// `yI` grows with every unit near the middle.
    units: UnitBlast,
}

impl Blast {
    /// The distance to a unit, and the force that throws it.
    fn strike(&mut self, feet: Vec2, kind: MookKind) -> (f32, Vec2) {
        let mut way = feet + Vec2::new(0.0, kind.unit_size().y * 0.5) - self.pos;
        let dist = way.length();
        let is_hurt = dist < self.units.kill;
        if is_hurt && way.x.abs() < self.units.range * 0.4 {
            way.x *= 0.66;
            self.units.lift *= 1.5;
        }
        let least = if is_hurt { 1.0 } else { 65.0 };
        let force = way / dist.max(least) * self.units.force + Vec2::Y * self.units.lift;
        (dist, force)
    }
}

/// `Unit.Knock`: the speed of an enemy whom a blast throws and does not hurt.
fn knocked(kind: MookKind, holds_shield: bool, vel: Vec2, force: Vec2) -> Vec2 {
    let to_side = |x: f32, most: f32| x.clamp(-most, most);
    if kind.is_heavy() && kind != MookKind::SuicideBig {
        // `MookBigGuy.Knock` and `MookHellBoomer.Knock`.
        let x = to_side(vel.x + force.x / 20.0, 200.0) + to_side(force.x / 2.0, 10.0);
        return Vec2::new(x, (vel.y + force.y / 5.0).min(300.0));
    }
    if holds_shield {
        // `KnockSimple`.
        let x = vel.x + to_side(force.x, 200.0);
        return Vec2::new(x, (vel.y + force.y * 0.3).min(300.0));
    }
    let force = match kind {
        MookKind::AlienBrute if force.y * 0.3 <= 60.0 => return vel,
        MookKind::AlienBrute => force * 0.3,
        _ => force,
    };
    let half = force.x / 2.0;
    let x = to_side(vel.x + half, 200.0) + to_side(half, 200.0);
    let knocked = Vec2::new(x, (vel.y + force.y).min(400.0));
    if kind == MookKind::SuicideBig {
        // `MookSuicide.Knock` with `knockAmountM = 0.66`.
        vel + (knocked - vel) * 0.66
    } else {
        knocked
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
    wrecks: Option<MessageReader<'w, 's, WreckBlast>>,
}

/// `MapController.DamageGround` of the weakest rockets and grenades.
const LEAST_DIG: i32 = 10;

#[derive(Clone, Copy, PartialEq)]
enum BlastKind {
    Plain,
    Noisy,
    Acid,
    Grenade(GrenadeBlast),
    Wreck,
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
const PIPE_UNITS: UnitBlast = UnitBlast::new(40.0, 30.0, 400.0, 600.0).raised(-4.0);

/// `Tank.GiveHeroesDeathGrace`: how near, and for how long.
const GRACE_REACH: Vec2 = Vec2::splat(48.0);
const GRACE_TIME: f32 = 0.33;

/// `Map.ExplodeUnits` and the heroes whom it does not hurt.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn throw_heroes_up(
    mut booms: MessageReader<Explosion>,
    mut noisy: Option<MessageReader<NoisyExplosion>>,
    mut acid: Option<MessageReader<AcidExplosion>>,
    mut pipes: Option<MessageReader<PipeBlast>>,
    mut wrecks: Option<MessageReader<WreckBlast>>,
    extraction: Option<Res<ExtractionState>>,
    (bro, coop_art): (Option<Res<ActiveBroDef>>, Option<Res<CoopArt>>),
    (mut buffs, mut coop_buffs): (
        Option<ResMut<ActiveSpecialBuffs>>,
        Option<ResMut<CoopBuffs>>,
    ),
    mut heroes: Query<(
        Option<&PlayerSlot>,
        &Transform,
        &mut Player,
        &mut Parachute,
        Option<&PlayerIntro>,
        Option<&mut PlayerLife>,
    )>,
) {
    let mut blasts: Vec<_> = booms.read().map(|b| (b.pos, b.units, false)).collect();
    if let Some(noisy) = &mut noisy {
        blasts.extend(noisy.read().map(|b| (b.0.pos, b.0.units, false)));
    }
    if let Some(acid) = &mut acid {
        blasts.extend(acid.read().map(|b| (b.blast.pos, b.blast.units, false)));
    }
    if let Some(pipes) = &mut pipes {
        blasts.extend(pipes.read().map(|b| (b.0, PIPE_UNITS, false)));
    }
    if let Some(wrecks) = &mut wrecks {
        blasts.extend(wrecks.read().map(|b| (b.pos, b.units, b.gives_grace)));
    }
    let boarded = extraction.is_some_and(|e| e.is_boarded());
    for (pos, units, gives_grace) in blasts {
        for (slot_opt, tf, mut hero, mut chute, intro, mut life) in &mut heroes {
            let slot = slot_opt.copied().unwrap_or(PlayerSlot::P1).0;
            let slot_def = if slot == 0 {
                bro.as_deref().map(|a| a.0)
            } else {
                coop_art
                    .as_deref()
                    .and_then(|a| a.def(slot))
                    .or_else(|| bro.as_deref().map(|a| a.0))
            };
            let piloting = buffs.as_deref().is_some_and(|p1| {
                CoopBuffs::get(slot, p1, coop_buffs.as_deref())
                    .tank_bro
                    .piloting
                    .is_some()
            });
            let is_dead = life.as_deref().is_some_and(|l| l.dead);
            if boarded || piloting || is_dead || intro.is_some_and(|intro| intro.pending) {
                continue;
            }
            let is_safe = life.as_deref().is_some_and(|l| l.invuln > 0.0);
            let feet = feet_of(tf, SPRITE_OFFSET_Y);
            if let Some(force) = units.force_on_hero(pos, feet).filter(|_| !is_safe) {
                let slot_buffs = buffs
                    .as_deref_mut()
                    .map(|p1| CoopBuffs::get_mut(slot, p1, coop_buffs.as_deref_mut()));
                let active_wrap = slot_def.map(ActiveBroDef);
                knock_hero(
                    &mut hero,
                    &mut chute,
                    active_wrap.as_ref(),
                    slot_buffs,
                    life.as_deref_mut(),
                    force,
                );
            }
            if let Some(life) = life.as_deref_mut()
                && gives_grace
                && (feet - pos).abs().cmplt(GRACE_REACH).all()
            {
                life.invuln = life.invuln.max(GRACE_TIME);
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
        (Entity, &mut MookCorpse, &Transform, Option<&mut Bursting>),
        (Without<Mook>, Without<PureEvil>),
    >,
) {
    let plain = |b: Explosion, kind| (b, kind, (b.pos, b.radius, b.damage.max(LEAST_DIG)));
    let grenades: Vec<GrenadeBlast> = (others.grenades.iter_mut())
        .flat_map(|blasts| blasts.read().copied())
        .collect();
    let mut all_booms: Vec<_> = (events.read())
        .map(|&b| {
            let Some(&grenade) = grenades.iter().find(|grenade| grenade.pos == b.pos) else {
                return plain(b, BlastKind::Plain);
            };
            (b, BlastKind::Grenade(grenade), (b.pos, b.radius, b.damage))
        })
        .collect();
    if let Some(nb) = others.noisy.as_mut() {
        all_booms.extend(nb.read().map(|b| plain(b.0, BlastKind::Noisy)));
    }
    if let Some(blasts) = others.acid.as_mut() {
        all_booms.extend(blasts.read().map(|b| (b.blast, BlastKind::Acid, b.ground)));
    }
    if let Some(blasts) = others.pipes.as_mut() {
        // `PipeBlock.Explode`.
        all_booms.extend(blasts.read().map(|&PipeBlast(pos)| {
            let blast = Explosion {
                pos,
                radius: 30.0,
                damage: 13,
                units: PIPE_UNITS,
                ..default()
            };
            (blast, BlastKind::Plain, (pos, 20.0, 5))
        }));
    }
    if let Some(blasts) = others.wrecks.as_mut() {
        all_booms.extend(blasts.read().map(|b| {
            let blast = Explosion {
                pos: b.pos,
                radius: 0.0,
                damage: b.damage,
                units: b.units,
                ..default()
            };
            (blast, BlastKind::Wreck, (b.pos, 0.0, 0))
        }));
    }
    let seconds = others.time.as_deref().map_or(0.0, |t| t.elapsed_secs());
    for (boom, kind_of_blast, (ground, range, dig)) in all_booms {
        let is_noisy = kind_of_blast == BlastKind::Noisy;
        let is_acid = kind_of_blast == BlastKind::Acid;
        let is_evil = matches!(kind_of_blast, BlastKind::Grenade(grenade) if grenade.is_evil);
        let (pos, radius) = (boom.pos, boom.radius);
        let look = match kind_of_blast {
            BlastKind::Plain | BlastKind::Grenade(_) => Some(VfxEvent::Explosion { pos, radius }),
            BlastKind::Noisy => Some(VfxEvent::NoisyExplosion { pos, radius }),
            // Each of them looks different.
            BlastKind::Acid | BlastKind::Wreck => None,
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
            let blaze = Blaze::new(radius * 1.4, 1).lighting_blocks();
            commands.spawn(blaze.at(pos));
        }
        let wear = if boom.is_fire {
            crate::terrain::scorch_ground
        } else {
            crate::terrain::blast_ground
        };
        let destroyed = terrain_hp
            .as_deref_mut()
            .map_or_else(Vec::new, |hp| wear(&mut grid, hp, ground, range, dig));
        if !destroyed.is_empty() {
            dirty.0 = true;
            show_debris(&destroyed, boom.pos, &mut sfx, &mut vfx);
        }
        // The first one of the two `Map.ExplodeUnits` of an enemy's grenade.
        let is_twice = |dist: f32| is_evil && dist < radius;
        let damage_at = |dist: f32| boom.damage * if is_twice(dist) { 2 } else { 1 };
        let units = boom.units;
        let mut blast = Blast {
            pos: pos + Vec2::Y * units.rise,
            units,
        };
        for (entity, mut mook, mut extra, tf) in &mut mooks {
            // Whom a wreck has just thrown off is not on the list of the units yet.
            let is_new = kind_of_blast == BlastKind::Wreck && mook.is_added();
            if !mook.alive || is_new {
                continue;
            }
            let mpos = tf.translation.truncate();
            let kind = extra.as_deref().map(|e| e.kind).unwrap_or_default();
            let feet = feet_of(tf, kind.frame_dims().2);
            let (dist, force) = blast.strike(feet, kind);
            let away = if mpos.x >= boom.pos.x { 1.0 } else { -1.0 };
            let can_tumble = extra.as_deref().is_none_or(MookExtra::tumbles);
            // `BackSomersault` in `Mook.Damage`.
            let flips = can_tumble && force.y > 200.0;
            let mut damage = damage_at(dist);
            if units.is_fire
                && dist < units.range
                && let Some(ex) = extra.as_deref_mut()
            {
                // `Map.ExplodeUnits` twice, or 0 points with a `direction` of 0.
                let felt = if dist < units.kill {
                    [damage - 1, 1].map(|damage| ex.feel_fire(damage, away != mook.facing))
                } else {
                    [Some(0), None]
                };
                damage = felt.iter().flatten().sum();
                if damage < ex.hp && felt.iter().any(Option::is_some) {
                    set_alight((&mut mook, ex, mpos), true, away, &mut sfx, &mut vfx);
                }
                if damage == 0 && dist < units.kill {
                    continue;
                }
            }
            if units.is_plasma
                && dist < units.kill
                && kind != MookKind::Pig
                && let Some(ex) = extra.as_deref_mut()
            {
                if !passes_shield(ex, mook.facing, damage, away) {
                    if ex.shield_damage > MOST_SHIELD_DAMAGE {
                        disarm_shield(&mut mook, ex, mpos, &mut sfx, &mut vfx);
                    }
                    continue;
                }
                show_shock(&mut sfx, &mut vfx, (kind, feet), true);
                damage = ex.shock.charge(damage, ex.hp);
            }
            if dist < units.kill {
                if let Some(ex) = extra.as_deref_mut()
                    && ex.has_shield
                    && !units.is_fire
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
                let left = extra.as_deref().map_or(1, |e| e.hp) - damage;
                if left > 0 {
                    if let Some(ex) = extra.as_deref_mut() {
                        ex.hp = left;
                    }
                    if flips {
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
            } else if dist < units.range
                && let Some(ex) = extra.as_deref_mut()
            {
                let holds_shield = ex.has_shield && away != mook.facing;
                mook.vel = knocked(kind, holds_shield, mook.vel, force);
                mook.grounded = false;
                if ex.has_shield {
                    disarm_shield(&mut mook, ex, mpos, &mut sfx, &mut vfx);
                }
                if flips {
                    commands.entity(entity).insert(ThrownMook::knocked());
                } else if can_tumble && kind.tumbles_over() {
                    commands.entity(entity).insert(ThrownMook::rolling());
                }
                if is_acid && !kind.is_alien() {
                    let enemy = (entity, &mut *mook, ex, tf);
                    let seed = seconds + mpos.x;
                    let sprites = sprites.as_deref();
                    acid::cover_enemy(&mut commands, sprites, &mut vfx, enemy, force, seed);
                }
            }
        }
        for (body, mut corpse, ctf, bursting) in &mut corpses {
            let feet = corpse.feet(ctf);
            let (dist, force) = blast.strike(feet, corpse.kind);
            if dist >= units.range {
                continue;
            }
            let hits = dist < units.kill;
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
                let mut damage = damage_at(dist);
                if units.is_plasma {
                    let hp = corpse.hp;
                    damage = corpse.shock.charge(damage, hp);
                    show_shock(&mut sfx, &mut vfx, (corpse.kind, feet), true);
                }
                corpse.hurt(damage);
                if let Some(mut bursting) = bursting {
                    bursting.hurt(damage);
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
            let dist = tf.translation.truncate().distance(blast.pos);
            if dist < units.kill {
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
