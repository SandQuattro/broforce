//! `DamageType.Shock` and `DamageType.Plasma`: the baton of Dredd. The shocks gather
//! on an enemy and hurt him when they are over, and the plasma blows him up.

use bevy::prelude::*;

use super::brutes::batter_mook;
use super::corpses::MookCorpse;
use super::mook_kinds::MookKind;
use super::mooks::{Mook, MookExtra};
use super::pulses::disarm_shield;
use super::reflexes::Pose;
use super::{DoodadSprites, feet_of};
use crate::audio::{Sfx, emit_sfx};
use crate::boomer::Bursting;
use crate::coop::{PlayerSlot, all_slots, slot_of};
use crate::flame_worm::enemy_step;
use crate::gore;
use crate::hanging::chance;
use crate::player::bros::damage_ground_range;
use crate::player::{EnemyExplosion, Player, PlayerFeedback, TAZER, UnitBlast, WreckBlast};
use crate::terrain::TerrainGrid;
use crate::undead::Undead;
use crate::vfx::{VfxEvent, emit_vfx};

/// `shockCounter` and `plasmaCounter`.
const SHOCK_TIME: f32 = 0.5;
const PLASMA_TIME: f32 = 0.33;
/// The same with [`MUCH_PLASMA`].
const SHORT_PLASMA_TIME: f32 = 0.1;
const MUCH_PLASMA: i32 = 7;
/// `Damage` with this much plasma kills everybody.
const DEADLY_PLASMA: i32 = 15;
/// More shocks than that tear him apart.
const MOST_SHOCKS: i32 = 28;
/// `tasedCount`: more shocks than that in a row bring the plasma.
const SHOCKS_TO_PLASMA: u32 = 12;
/// `shieldDamage`: more than that takes the shield away.
pub(super) const MOST_SHIELD_DAMAGE: i32 = 35;
/// Below the `gibThreshold` of everyone.
const TORN: i32 = -26;

/// `CheckPlasmaDeath`.
const PLASMA_BLAST: UnitBlast = UnitBlast::new(44.0, 32.0, 150.0, 90.0).charging();
const SHAKE: f32 = 0.4;

const FRAME_TIME: f32 = 0.033;

/// `shockDamage` and `plasmaDamage`, and the time up to their end.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shock {
    pub damage: i32,
    left: f32,
    pub plasma: i32,
    plasma_left: f32,
}

impl Shock {
    /// `DamageType.Shock`.
    fn jolt(&mut self) {
        self.damage += 1;
        self.left = SHOCK_TIME;
    }

    /// `DamageType.Plasma`. Returns the damage to one with so much health.
    pub(super) fn charge(&mut self, damage: i32, hp: i32) -> i32 {
        let damage = if damage >= DEADLY_PLASMA {
            self.plasma = (self.plasma + 4).min(50);
            (hp + 1).clamp(1, 1000)
        } else {
            self.plasma += 1;
            if self.plasma > 1 { damage } else { 0 }
        };
        self.plasma_left = if self.plasma < MUCH_PLASMA {
            PLASMA_TIME
        } else {
            SHORT_PLASMA_TIME
        };
        damage
    }

    /// The plasma that blows up now.
    fn lose_plasma(&mut self, dt: f32) -> Option<i32> {
        if self.plasma_left <= 0.0 {
            return None;
        }
        self.plasma_left = (self.plasma_left - dt).max(0.0);
        let is_over = self.plasma_left <= 0.0;
        let plasma = is_over.then(|| std::mem::take(&mut self.plasma));
        plasma.filter(|&plasma| plasma > 1)
    }

    /// The damage of the shocks that are over.
    fn lose_shocks(&mut self, kind: MookKind, hp: i32, dt: f32) -> Option<i32> {
        if self.left <= 0.0 {
            return None;
        }
        self.left = (self.left - dt).max(0.0);
        if self.damage > MOST_SHOCKS {
            let damage = std::mem::take(&mut self.damage);
            // `GibOnImpact`. `canGib` of the brute is off.
            let is_torn = kind != MookKind::AlienBrute;
            return Some(if is_torn {
                damage.max(hp - TORN)
            } else {
                damage
            });
        }
        (self.left <= 0.0 && hp > 0).then(|| std::mem::take(&mut self.damage))
    }

    pub(super) fn is_on(&self) -> bool {
        self.left > 0.0 || self.plasma_left > 0.0
    }

    /// `Mook.AnimateIdle` of a living one.
    pub(super) fn pose(&self, frame: i32) -> Pose {
        Pose {
            cell: (6 + frame.rem_euclid(2) as usize, 3),
            frame_time: FRAME_TIME,
            hides_gun: true,
        }
    }

    /// `ShowDeadElectrifiedFrame`.
    pub(super) fn dead_cell(
        &self,
        kind: MookKind,
        lies: bool,
        time: f32,
    ) -> Option<(usize, usize)> {
        let step = (time / FRAME_TIME) as usize % 2;
        let on_ground = usize::from(lies);
        let cell = match kind {
            MookKind::AlienXenomorph => (15 + on_ground + 2 * step, 0),
            MookKind::UndeadBomber => (14 + 2 * on_ground + step, 3),
            _ => (15 + 2 * on_ground + step, 3),
        };
        (self.left > 0.0 || self.plasma > 0).then_some(cell)
    }
}

/// `MookRiotShield.Damage` of `damage` that flies to the `side`: whether it comes past
/// the shield.
pub(super) fn passes_shield(ex: &mut MookExtra, facing: f32, damage: i32, side: f32) -> bool {
    if ex.kind == MookKind::RiotShield {
        ex.shield_damage += damage;
    }
    !ex.has_shield || ex.panic > 0.0 || ex.fire_on_shield > 35 || side == facing
}

/// `CreateElectricShockPuff` and `PlayZappedSound`.
pub(super) fn show_shock(
    sfx: &mut Option<ResMut<Messages<Sfx>>>,
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
    (kind, feet): (MookKind, Vec2),
    is_plasma: bool,
) {
    let height = if kind.is_big_guy() || kind == MookKind::SuicideBig {
        14.0
    } else {
        8.0
    };
    let pos = feet + Vec2::Y * height;
    emit_vfx(vfx, VfxEvent::ElectricShock { pos });
    if is_plasma {
        emit_sfx(sfx, Sfx::Zapped);
    }
}

/// `immuneToPlasmaShock`.
fn is_immune(kind: MookKind) -> bool {
    kind.is_heavy() || kind == MookKind::AlienBrute
}

/// `stunTime`, and `Stop` of those who are not immune.
fn stop(mook: &mut Mook, ex: &mut MookExtra, immune: f32, others: f32) {
    let time = if is_immune(ex.kind) {
        immune
    } else {
        mook.vel.x = 0.0;
        others
    };
    mook.stun = mook.stun.max(time);
    ex.dazed = ex.dazed.max(time);
}

/// The three sources of damage in the order of a frame.
#[derive(Clone, Copy)]
enum Source {
    Baton,
    Plasma,
    Shocks,
}

const SOURCES: [Source; 3] = [Source::Baton, Source::Plasma, Source::Shocks];

/// `Damage` with a force up.
#[derive(Default)]
struct Blow {
    damage: i32,
    force: f32,
    /// `plasmaDamage` of one whom it tears apart.
    plasma: i32,
    /// `DamageType.Explosion`.
    is_blast: bool,
}

impl Blow {
    fn plain(damage: i32) -> Self {
        Self {
            damage,
            ..default()
        }
    }

    /// `Mook.Update`.
    fn of(source: Source, shock: &mut Shock, kind: MookKind, hp: i32, dt: f32) -> Option<Self> {
        let (damage, plasma, is_blast) = match source {
            Source::Baton => return None,
            Source::Plasma => {
                let plasma = shock.lose_plasma(dt)?;
                (plasma * 10, plasma, true)
            }
            Source::Shocks => (shock.lose_shocks(kind, hp, dt)?, shock.plasma, false),
        };
        Some(Self {
            damage,
            force: 100.0,
            plasma,
            is_blast,
        })
    }
}

/// `CheckPlasmaDeath` of one whom `blow` leaves with so much health.
fn check_plasma(
    grid: &mut TerrainGrid,
    fb: &mut PlayerFeedback,
    (kind, feet): (MookKind, Vec2),
    blow: &Blow,
    left: i32,
) {
    if blow.plasma < 1 || !gore::flies_apart(kind, left) {
        return;
    }
    let pos = feet + Vec2::Y * 8.0;
    emit_vfx(&mut fb.vfx, VfxEvent::WhiteFlash { pos });
    if let Some(shake) = fb.shake.as_deref_mut() {
        shake.trauma = shake.trauma.max((SHAKE * 0.8).sqrt());
    }
    if !blow.is_blast {
        return;
    }
    damage_ground_range(grid, fb, feet, 28.0, 5);
    for i in 0..5 {
        let seed = feet.x + i as f32 * 1.7;
        let way = Vec2::new(chance(seed), chance(seed + 0.6)) * 2.0 - 1.0;
        let pos = feet + Vec2::new(way.x * 8.0, 5.0 + way.y * 4.0);
        emit_vfx(&mut fb.vfx, VfxEvent::RocketSmoke { pos });
    }
    if let Some(wrecks) = fb.wrecks.as_deref_mut() {
        wrecks.write(WreckBlast {
            pos: feet,
            damage: DEADLY_PLASMA,
            units: PLASMA_BLAST,
            gives_grace: false,
        });
    }
}

/// A strike of a baton.
struct Jolt {
    target: Entity,
    plasma: i32,
    side: f32,
}

/// `BroDredd.PerformTazerMeleeAttack` and `Mook.Update`.
#[allow(clippy::too_many_arguments)]
pub fn run_shocks(
    mut commands: Commands,
    time: Res<Time>,
    mut grid: ResMut<TerrainGrid>,
    mut fb: PlayerFeedback,
    mut enemy_booms: Option<ResMut<Messages<EnemyExplosion>>>,
    sprites: Option<Res<DoodadSprites>>,
    heroes: Query<(Option<&PlayerSlot>, &Player)>,
    mut mooks: Query<(Entity, &mut Mook, &mut MookExtra, &Transform)>,
    mut bodies: Query<
        (
            Entity,
            &mut MookCorpse,
            &Transform,
            Option<&mut Undead>,
            Option<&mut Bursting>,
        ),
        Without<Mook>,
    >,
) {
    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    let hits = fb.strikes.as_deref().map_or(&[][..], |all| &all.hits);
    let mut struck: Vec<(Entity, PlayerSlot)> = Vec::new();
    for hit in hits.iter().filter(|hit| hit.tag == TAZER) {
        // Each of them strikes one unit at a time.
        if !struck.iter().any(|(_, hero)| *hero == hit.hero) {
            struck.push((hit.target, hit.hero));
        }
    }
    let mut jolts: Vec<Jolt> = Vec::new();
    for (target, hero) in struck {
        let Some(buffs) = fb.buffs_for_mut(hero.0) else {
            continue;
        };
        let before = buffs.dredd_tased.filter(|(unit, _)| *unit == target);
        let count = before.map_or(0, |(_, count)| count + 1);
        buffs.dredd_tased = Some((target, count));
        let player = heroes.iter().find(|(slot, _)| slot_of(*slot) == hero);
        jolts.push(Jolt {
            target,
            plasma: plasma_after(count),
            side: player.map_or(1.0, |(_, player)| player.facing),
        });
    }
    let jolt_of = |unit: Entity| jolts.iter().find(|jolt| jolt.target == unit);

    for (entity, mut mook, mut ex, tf) in &mut mooks {
        let jolt = jolt_of(entity);
        let is_struck = jolt.is_some();
        let (plasma, side) = jolt.map_or((0, 1.0), |jolt| (jolt.plasma, jolt.side));
        if !mook.alive || !is_struck && ex.shock == Shock::default() {
            continue;
        }
        let kind = ex.kind;
        let feet = feet_of(tf, kind.frame_dims().2);
        for source in SOURCES {
            let blow = if !matches!(source, Source::Baton) {
                let hp = ex.hp;
                let blow = Blow::of(source, &mut ex.shock, kind, hp, dt);
                let is_felt = |blow: &Blow| {
                    let passes = passes_shield(&mut ex, mook.facing, blow.damage, -mook.facing);
                    if ex.has_shield && (blow.is_blast || ex.shield_damage > MOST_SHIELD_DAMAGE) {
                        let center = tf.translation.truncate();
                        disarm_shield(&mut mook, &mut ex, center, &mut fb.sfx, &mut fb.vfx);
                    }
                    passes
                };
                blow.filter(is_felt)
            } else if is_struck && kind == MookKind::Pig {
                Some(Blow::plain(1 + plasma))
            } else if is_struck {
                // `Mathf.Sign(0)` is 1.
                if passes_shield(&mut ex, mook.facing, 1, 1.0) {
                    show_shock(&mut fb.sfx, &mut fb.vfx, (kind, feet), false);
                    if ex.shock.damage == 0 {
                        mook.frame = 0;
                    }
                    ex.shock.jolt();
                    stop(&mut mook, &mut ex, 0.33, 0.7);
                    emit_sfx(&mut fb.sfx, kind.voice(Sfx::GibSplat));
                }
                (plasma > 0 && passes_shield(&mut ex, mook.facing, plasma, side)).then(|| {
                    show_shock(&mut fb.sfx, &mut fb.vfx, (kind, feet), true);
                    mook.frame = 0;
                    let hp = ex.hp;
                    let damage = ex.shock.charge(plasma, hp);
                    stop(&mut mook, &mut ex, 0.0, 0.5);
                    Blow::plain(damage)
                })
            } else {
                None
            };
            let Some(blow) = blow else {
                continue;
            };
            let left = ex.hp - blow.damage;
            if left > 0 {
                ex.hp = left;
                continue;
            }
            check_plasma(&mut grid, &mut fb, (kind, feet), &blow, left);
            let body = batter_mook(
                &mut commands,
                &mut fb,
                &mut enemy_booms,
                sprites.as_deref(),
                (entity, &mut mook, &mut ex, tf),
                blow.damage,
                gore::thrown_by(Vec2::Y * blow.force),
            );
            for slot in all_slots() {
                if let Some(body) = body
                    && let Some(buffs) = fb.buffs_for_mut(slot.0)
                    && let Some((unit, _)) = &mut buffs.dredd_tased
                    && *unit == entity
                {
                    *unit = body;
                }
            }
            break;
        }
    }

    for (entity, mut body, tf, mut undead, mut bursting) in &mut bodies {
        let jolt = jolt_of(entity);
        let is_struck = jolt.is_some();
        let plasma = jolt.map_or(0, |jolt| jolt.plasma);
        if !is_struck && body.shock == Shock::default() {
            continue;
        }
        let kind = body.kind;
        let feet = body.feet(tf);
        for source in SOURCES {
            let blow = if !matches!(source, Source::Baton) {
                let hp = body.hp;
                Blow::of(source, &mut body.shock, kind, hp, dt)
            } else if is_struck && kind == MookKind::Pig {
                Some(Blow::plain(1 + plasma))
            } else if is_struck {
                show_shock(&mut fb.sfx, &mut fb.vfx, (kind, feet), false);
                emit_sfx(&mut fb.sfx, Sfx::GibSplat);
                body.shock.jolt();
                body.hurt(0);
                // The hop of `Death`.
                (body.vel, body.grounded, body.time) = (Vec2::new(0.0, 25.0), false, 0.0);
                (plasma > 0).then(|| {
                    show_shock(&mut fb.sfx, &mut fb.vfx, (kind, feet), true);
                    let hp = body.hp;
                    Blow::plain(body.shock.charge(plasma, hp))
                })
            } else {
                None
            };
            let Some(blow) = blow else {
                continue;
            };
            body.hurt(blow.damage);
            check_plasma(&mut grid, &mut fb, (kind, feet), &blow, body.hp);
            if let Some(bursting) = bursting.as_deref_mut() {
                bursting.hurt(blow.damage);
                continue;
            }
            body.blow = Vec2::Y * blow.force;
            body.vel = gore::thrown_by(body.blow);
            (body.grounded, body.time) = (false, 0.0);
            gore::bleed(&mut fb.vfx, kind, feet, body.vel);
        }
        if is_struck && let Some(undead) = undead.as_deref_mut() {
            undead.doze();
        }
    }
}

/// The plasma of so many shocks in a row (`tasedCount`).
pub fn plasma_after(count: u32) -> i32 {
    if count > SHOCKS_TO_PLASMA {
        (count / SHOCKS_TO_PLASMA) as i32
    } else {
        0
    }
}
