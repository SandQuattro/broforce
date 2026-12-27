//! The undead bombers of Hell (`MookSuicideUndead`, `UndeadSuicideAI`), who
//! leap at the hero, and the bodies that explode: theirs and the melters'.

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::doodads::{
    EnemyClock, HeroPlace, Mook, MookCorpse, MookExtra, MookKind, ThrownMook, feet_of,
};
use crate::gore;
use crate::hanging::{cell_of, is_frozen};
use crate::melter;
use crate::parallax::TILE;
use crate::player::{AcidExplosion, EnemyExplosion, Explosion, SPRITE_OFFSET_Y};
use crate::spikes::Impaled;
use crate::terrain::TerrainGrid;
use crate::vfx::{CameraShake, VfxEvent, emit_vfx};

/// `suicideTimer`.
pub const CHARGE_TIME: f32 = 8.0;
/// `suicideDelay`: no leap in the first moments of the charge.
const LEAP_DELAY: f32 = 0.5;
const LEAP_REACH: Vec2 = Vec2::new(54.0, 24.0);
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
    is_melter: bool,
    left: f32,
    /// `Gib` does not wait for anything.
    is_gibbed: bool,
}

impl Fuse {
    /// Of a body with this health.
    pub fn new(kind: MookKind, health: i32) -> Self {
        let is_melter = kind == MookKind::AlienMelter;
        let left = if is_melter {
            melter::DEATH_TIME
        } else {
            FUSE_TIME
        };
        Self {
            is_melter,
            left,
            is_gibbed: health < BURSTS_BELOW,
        }
    }

    pub fn cut(&mut self) {
        self.is_gibbed = true;
    }

    /// `AlienMelter.ThrowMook`.
    pub fn of_thrown_melter() -> Self {
        Self {
            is_melter: true,
            left: melter::THROWN_TIME,
            is_gibbed: false,
        }
    }
}

/// `MakeEffects` of one who is gone already.
pub fn blow_up(commands: &mut Commands, kind: MookKind, feet: Vec2, is_gibbed: bool) {
    let at = feet + Vec2::new(0.0, SPRITE_OFFSET_Y);
    let fuse = Fuse {
        is_melter: kind == MookKind::AlienMelter,
        left: 0.0,
        is_gibbed,
    };
    commands.spawn((fuse, Transform::from_translation(at.extend(0.0))));
}

/// `UndeadSuicideAI.GetInput` and `DoAlertedThink`: he leaps at a hero who is
/// near, and before a gap in the floor.
#[allow(clippy::type_complexity)]
pub fn leap_undead_bombers(
    mut commands: Commands,
    grid: Res<TerrainGrid>,
    clock: EnemyClock,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    hero: HeroPlace,
    mut bombers: Query<(Entity, &mut Mook, &MookExtra, &Transform), Without<ThrownMook>>,
) {
    if is_frozen(&clock) {
        return;
    }
    let hero = hero.feet();
    for (entity, mut mook, ex, tf) in &mut bombers {
        let charges = ex.kind == MookKind::UndeadBomber
            && ex.suicide_armed
            && ex.suicide_timer < CHARGE_TIME - LEAP_DELAY;
        let upset = mook.stun > 0.0 || ex.panic > 0.0 || ex.burning > 0.0 || ex.dance > 0.0;
        if !charges || upset || !mook.alive || !mook.grounded {
            continue;
        }
        let feet = feet_of(tf, SPRITE_OFFSET_Y);
        let near = hero.is_some_and(|hero| {
            let way = hero - feet;
            way.x * mook.facing > 0.0 && way.abs().cmple(LEAP_REACH).all()
        });
        let (col, row) = (cell_of(feet.x), cell_of(feet.y));
        let centre = col as f32 * TILE;
        let at_gap = (feet.x - centre) * mook.facing >= 0.0
            && !grid.is_solid(col + mook.facing as i32, row - 1);
        if near || at_gap {
            mook.vel = LEAP * Vec2::new(mook.facing, 1.0);
            mook.grounded = false;
            commands.entity(entity).insert(ThrownMook::rolling());
            emit_sfx(&mut sfx, Sfx::BomberLeap);
        }
    }
}

/// `Update` of a dead `MookSuicideUndead` and `AlienMelter`, `RunWarning`, and
/// `MakeEffects`.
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
        Option<&MookCorpse>,
        Has<Impaled>,
    )>,
) {
    if is_frozen(&clock) {
        return;
    }
    let dt = clock.step(&time);
    for (entity, mut fuse, tf, sprite, body, is_impaled) in &mut fuses {
        fuse.left -= dt;
        let flies = body.is_some_and(|body| !body.grounded) && !is_impaled;
        if fuse.is_melter && flies {
            // He bursts where he falls.
            fuse.left = fuse.left.max(0.001);
        }
        if fuse.left > 0.0 && !fuse.is_gibbed {
            if let Some(mut sprite) = sprite {
                // One flash of 0.0667 s in every 0.175 s, and then in every 0.133 s.
                let period = if fuse.left < 0.175 { 0.133 } else { 0.175 };
                let flashes = fuse.left < 0.5 && fuse.left % period < 0.0667;
                sprite.color = if flashes { FLASH } else { Color::WHITE };
            }
            continue;
        }
        commands.entity(entity).try_despawn();
        let feet = feet_of(tf, SPRITE_OFFSET_Y);
        if fuse.is_melter {
            let place = (feet, fuse.is_gibbed);
            let blasts = &mut acid_blasts;
            melter::burst(&mut commands, blasts, &mut sfx, &mut vfx, &mut shake, place);
            continue;
        }
        let (pos, radius, damage) = (feet + Vec2::new(0.0, 10.0), BLAST_RADIUS, BLAST_DAMAGE);
        if let Some(booms) = booms.as_deref_mut() {
            booms.write(Explosion {
                pos,
                radius,
                damage,
            });
        }
        if let Some(booms) = enemy_booms.as_deref_mut() {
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
        emit_vfx(&mut vfx, VfxEvent::BarrelSparks { pos });
        let kind = MookKind::UndeadBomber;
        gore::blow_apart(&mut vfx, kind, feet);
        emit_vfx(&mut vfx, VfxEvent::BloodBlast { kind, feet });
    }
}
