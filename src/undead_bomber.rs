//! The fuses of the bombers (`MookSuicide`, `MookSuicideUndead`), the leap of an
//! undead one, and the bodies that explode: theirs and the melters'.

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::beheading::Victim;
use crate::doodads::{
    EnemyClock, Mook, MookCorpse, MookExtra, MookKind, ThrownMook, feet_of,
    trigger_suicide_detonation,
};
use crate::gore;
use crate::hanging::is_frozen;
use crate::melter;
use crate::player::{
    AcidExplosion, BOMBER_BLAST, EnemyExplosion, Explosion, SPRITE_OFFSET_Y, UnitBlast,
};
use crate::spikes::Impaled;
use crate::vfx::{CameraShake, VfxEvent, emit_vfx};

/// `panicCounter`: how often a spark flies off a fuse, and from where.
const SPARKS_EACH: f32 = 0.0455;
const FUSE_AT: Vec2 = Vec2::new(4.0, 10.0);
/// `PressSpecial`: 1.2 of the speed of 140 and 0.9 of the jump force of 200.
const LEAP: Vec2 = Vec2::new(168.0, 180.0);
/// `deathCounter`.
const FUSE_TIME: f32 = 0.7;
/// `gibThreshold`.
const BURSTS_BELOW: i32 = -10;
const BLAST_RADIUS: f32 = 40.0;
const BLAST_DAMAGE: i32 = 9;
/// Brighter than the picture (`warningMaterial`).
const FLASH: Color = Color::linear_rgb(4.0, 4.0, 4.0);

/// A dead bomber or melter, or the place where a living one blows up.
#[derive(Component)]
pub struct Fuse {
    who: Victim,
    left: f32,
    /// `Gib` does not wait for anything.
    is_gibbed: bool,
    /// `dontDamageHeros`.
    is_friendly: bool,
}

impl Fuse {
    /// Of a body with this health.
    pub fn new(who: Victim, health: i32) -> Self {
        let left = if who.kind == MookKind::AlienMelter {
            melter::DEATH_TIME
        } else {
            FUSE_TIME
        };
        Self {
            who,
            left,
            is_gibbed: health < BURSTS_BELOW,
            is_friendly: false,
        }
    }

    /// `AlienMelter.ThrowMook`.
    pub fn of_thrown_melter() -> Self {
        Self {
            left: melter::THROWN_TIME,
            ..Self::new(MookKind::AlienMelter.into(), 0)
        }
    }

    /// `SetFriendlyExplosion`.
    pub fn befriend(&mut self) {
        self.is_friendly = true;
    }

    /// `ReduceDeathTimer` by the machete of a hero.
    pub fn set_off(&mut self) {
        self.befriend();
        self.left = 0.01;
    }
}

/// `MakeEffects` of one who is gone already.
pub fn blow_up(commands: &mut Commands, who: impl Into<Victim>, feet: Vec2, is_gibbed: bool) {
    let at = feet + Vec2::new(0.0, SPRITE_OFFSET_Y);
    let fuse = Fuse {
        left: 0.0,
        is_gibbed,
        ..Fuse::new(who.into(), 0)
    };
    commands.spawn((fuse, Transform::from_translation(at.extend(0.0))));
}

/// `MookSuicideUndead.PressSpecial`.
pub fn leap(
    commands: &mut Commands,
    entity: Entity,
    mook: &mut Mook,
    sfx: &mut Option<ResMut<Messages<Sfx>>>,
) {
    mook.vel = LEAP * Vec2::new(mook.facing, 1.0);
    mook.grounded = false;
    commands.entity(entity).insert(ThrownMook::rolling());
    emit_sfx(sfx, Sfx::BomberLeap);
}

/// `RunWarning`: one flash of 0.0667 s in every 0.175 s, and then in every 0.133 s.
fn flashes(left: f32) -> bool {
    let period = if left < 0.175 { 0.133 } else { 0.175 };
    left < 0.5 && left % period < 0.0667
}

/// `MookSuicide.Update` of a living bomber: the sparks off his fuse (`hasCharged`),
/// and the flashes of a burning one.
pub fn spark_fuses(
    time: Res<Time>,
    clock: EnemyClock,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mut bombers: Query<(&Mook, &mut MookExtra, &Transform, &mut Sprite)>,
) {
    if is_frozen(&clock) {
        return;
    }
    let dt = clock.step(&time);
    for (mook, mut ex, tf, mut sprite) in &mut bombers {
        if !ex.kind.is_bomber() || !mook.alive {
            continue;
        }
        if ex.mind.has_screamed() {
            ex.spark_in -= dt;
            if ex.spark_in <= 0.0 {
                ex.spark_in += SPARKS_EACH;
                let pos = feet_of(tf, SPRITE_OFFSET_Y) + FUSE_AT * Vec2::new(mook.facing, 1.0);
                emit_vfx(&mut vfx, VfxEvent::BarrelSparks { pos });
            }
        }
        // `burnTime` goes twice as fast as the time of the flashes.
        let is_near_end = ex.burning > 0.0 && ex.burning < 0.35;
        if is_near_end && ex.headless.is_none() && flashes(ex.burning * 0.5) {
            sprite.color = FLASH;
        }
    }
}

/// `Update` of a dead `MookSuicide`, `MookSuicideUndead`, and `AlienMelter`,
/// `RunWarning`, and `MakeEffects`.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn burn_fuses(
    mut commands: Commands,
    time: Res<Time>,
    clock: EnemyClock,
    mut booms: Option<ResMut<Messages<Explosion>>>,
    mut enemy_booms: Option<ResMut<Messages<EnemyExplosion>>>,
    mut acid_blasts: Option<ResMut<Messages<AcidExplosion>>>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mut shake: Option<ResMut<CameraShake>>,
    mut fuses: Query<(
        Entity,
        &mut Fuse,
        &Transform,
        Option<&mut Sprite>,
        Option<&mut MookCorpse>,
        Has<Impaled>,
    )>,
) {
    if is_frozen(&clock) {
        return;
    }
    let dt = clock.step(&time);
    for (entity, mut fuse, tf, sprite, body, is_impaled) in &mut fuses {
        let flies = body.as_ref().is_some_and(|body| !body.grounded) && !is_impaled;
        if let Some(mut body) = body
            && std::mem::take(&mut body.is_hurt)
        {
            // `Damage` of a dead one.
            *fuse = Fuse {
                is_friendly: fuse.is_friendly,
                ..Fuse::new(fuse.who, body.hp)
            };
        }
        fuse.left -= dt;
        let kind = fuse.who.kind;
        let is_melter = kind == MookKind::AlienMelter;
        if is_melter && flies {
            // He bursts where he falls.
            fuse.left = fuse.left.max(0.001);
        }
        if fuse.left > 0.0 && !fuse.is_gibbed {
            if let Some(mut sprite) = sprite {
                let is_bright = flashes(fuse.left) && !fuse.who.headless;
                sprite.color = if is_bright { FLASH } else { Color::WHITE };
            }
            continue;
        }
        commands.entity(entity).try_despawn();
        let feet = feet_of(tf, SPRITE_OFFSET_Y);
        // `playerNum` of 10.
        let is_harmless = fuse.is_gibbed || fuse.is_friendly;
        if is_melter {
            let place = (feet, is_harmless);
            let blasts = &mut acid_blasts;
            melter::burst(&mut commands, blasts, &mut sfx, &mut vfx, &mut shake, place);
            continue;
        }
        if matches!(kind, MookKind::Suicide | MookKind::SuicideBig) {
            let hurts_heroes = if is_harmless {
                &mut None
            } else {
                &mut enemy_booms
            };
            trigger_suicide_detonation(
                &mut commands,
                fuse.who,
                feet,
                &mut booms,
                hurts_heroes,
                &mut sfx,
                &mut vfx,
            );
            continue;
        }
        let (pos, radius, damage) = (feet, BLAST_RADIUS, BLAST_DAMAGE);
        // `Gib`: `blastForce` x 0.55.
        let units = if fuse.is_gibbed {
            UnitBlast::new(radius, radius, 440.0, 165.0)
        } else {
            BOMBER_BLAST
        };
        if let Some(booms) = booms.as_deref_mut() {
            booms.write(Explosion {
                pos,
                radius,
                damage,
                units,
                ..default()
            });
        }
        if let Some(booms) = enemy_booms.as_deref_mut()
            && !is_harmless
        {
            booms.write(EnemyExplosion {
                pos,
                radius,
                damage,
            });
        }
        if let Some(shake) = shake.as_deref_mut() {
            shake.add(1.0);
        }
        emit_sfx(&mut sfx, Sfx::BomberDeath);
        let sparks = VfxEvent::BarrelSparks {
            pos: feet + Vec2::new(0.0, 10.0),
        };
        emit_vfx(&mut vfx, sparks);
        gore::blow_apart(&mut vfx, kind, feet);
        emit_vfx(&mut vfx, VfxEvent::BloodBlast { kind, feet });
    }
}
