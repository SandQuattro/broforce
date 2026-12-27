//! The undead bombers of Hell (`MookSuicideUndead`, `UndeadSuicideAI`): they
//! leap at the hero, and even their bodies explode.

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::doodads::{EnemyClock, HeroPlace, Mook, MookExtra, MookKind, ThrownMook, feet_of};
use crate::gore;
use crate::hanging::{cell_of, is_frozen};
use crate::parallax::TILE;
use crate::player::{EnemyExplosion, Explosion, SPRITE_OFFSET_Y};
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

/// A dead bomber, or the place where a living one blows up.
#[derive(Component)]
pub struct Fuse {
    left: f32,
}

impl Fuse {
    /// Of a body with this health.
    pub fn new(health: i32) -> Self {
        let left = if health < BURSTS_BELOW {
            0.0
        } else {
            FUSE_TIME
        };
        Self { left }
    }

    pub fn cut(&mut self) {
        self.left = 0.0;
    }
}

/// `MakeEffects` of a bomber who is gone already.
pub fn blow_up(commands: &mut Commands, feet: Vec2) {
    let at = feet + Vec2::new(0.0, SPRITE_OFFSET_Y);
    let fuse = Fuse { left: 0.0 };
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

/// `MookSuicideUndead.Update` of a dead one, `RunWarning`, and `MakeEffects`.
#[allow(clippy::too_many_arguments)]
pub fn burn_fuses(
    mut commands: Commands,
    time: Res<Time>,
    clock: EnemyClock,
    mut booms: Option<ResMut<Messages<Explosion>>>,
    mut enemy_booms: Option<ResMut<Messages<EnemyExplosion>>>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mut shake: Option<ResMut<CameraShake>>,
    mut fuses: Query<(Entity, &mut Fuse, &Transform, Option<&mut Sprite>)>,
) {
    if is_frozen(&clock) {
        return;
    }
    let dt = clock.step(&time);
    for (entity, mut fuse, tf, sprite) in &mut fuses {
        fuse.left -= dt;
        if fuse.left > 0.0 {
            if let Some(mut sprite) = sprite {
                // One flash of 0.0667 s in every 0.175 s, and then in every 0.133 s.
                let period = if fuse.left < 0.175 { 0.133 } else { 0.175 };
                let flashes = fuse.left < 0.5 && fuse.left % period < 0.0667;
                sprite.color = if flashes { FLASH } else { Color::WHITE };
            }
            continue;
        }
        commands.entity(entity).try_despawn();
        let (pos, radius, damage) = (
            feet_of(tf, SPRITE_OFFSET_Y) + Vec2::new(0.0, 10.0),
            BLAST_RADIUS,
            BLAST_DAMAGE,
        );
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
        let feet = pos - Vec2::new(0.0, 10.0);
        let kind = MookKind::UndeadBomber;
        gore::blow_apart(&mut vfx, kind, feet);
        emit_vfx(&mut vfx, VfxEvent::BloodBlast { kind, feet });
    }
}
