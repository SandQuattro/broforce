//! What the vehicles of the enemies have in common (`Tank`, `PolymorphicAI`).

use bevy::audio::Volume;
use bevy::prelude::*;

use crate::audio::{Sfx, SoundBank, emit_sfx};
use crate::doodads::{DoodadSprites, Mook, MookExtra, unit_in_reach};
use crate::flame_worm::strike_all;
use crate::parallax::ParallaxCamera;
use crate::player::{EnemyExplosion, PlayerFeedback};
use crate::save::GameSettings;
use crate::triggers::view_half;
use crate::vfx::{VfxEvent, emit_vfx};

pub const GRAVITY: f32 = 800.0;
/// A vehicle that fell out of the map ends here.
pub const OUT_OF_MAP: f32 = -100.0;
/// `lastDamageTime`.
const BLOW_PAUSE: f32 = 0.096;
/// `MakeEffectsDeath`.
const BLAST_DAMAGE: i32 = 12;
const BLAST_REACH: Vec2 = Vec2::new(48.0, 32.0);

/// `DoIdleThink`: it waits before and after every look around.
const FIRST_LOOK: f32 = 0.4;
const LOOK_PAUSE: f32 = 0.8;
/// How far beyond the picture a driver thinks (`PolymorphicAI.Update`).
pub const THINK_MARGIN: Vec2 = Vec2::splat(128.0);

/// `Tank.Damage`: soon after a blow the next ones do only 1 damage.
#[derive(Debug, Clone)]
pub struct Armor {
    pub hp: i32,
    rest: f32,
}

impl Armor {
    pub fn new(hp: i32) -> Self {
        Self { hp, rest: 0.0 }
    }

    pub fn cool(&mut self, dt: f32) {
        self.rest -= dt;
    }

    pub fn take(&mut self, damage: i32) {
        if self.rest > 0.0 {
            self.hp -= damage.min(1);
        } else {
            self.rest = BLOW_PAUSE;
            self.hp -= damage;
        }
    }
}

/// `Tank.MakeEffectsDeath`: it hurts only the other enemies.
pub fn blow_up(
    commands: &mut Commands,
    fb: &mut PlayerFeedback,
    enemy_booms: &mut Option<ResMut<Messages<EnemyExplosion>>>,
    sprites: Option<&DoodadSprites>,
    mooks: &mut Query<(Entity, &mut Mook, &mut MookExtra, &Transform)>,
    at: Vec2,
) {
    let blow = (BLAST_DAMAGE, Vec2::new(0.0, 200.0));
    strike_all(
        commands,
        fb,
        enemy_booms,
        sprites,
        mooks,
        None,
        blow,
        |kind, feet| unit_in_reach(at, BLAST_REACH, feet, kind.unit_size()),
    );
    let blast = VfxEvent::Explosion {
        pos: at + Vec2::new(0.0, 12.0),
        radius: 24.0,
    };
    emit_vfx(&mut fb.vfx, blast);
    emit_sfx(&mut fb.sfx, Sfx::Explosion);
}

/// Whether a place is in the picture or at most `margin` away from it.
pub fn is_near(view: &Transform, at: Vec2, margin: Vec2) -> bool {
    let away = (at - view.translation.truncate()).abs();
    away.cmple(view_half(view) + margin).all()
}

/// The time up to the next look of a driver who waits for the hero.
#[derive(Debug, Clone, PartialEq)]
pub struct Lookout(f32);

impl Default for Lookout {
    fn default() -> Self {
        Self(FIRST_LOOK)
    }
}

impl Lookout {
    /// `LookForEnemy`: true when he sets out.
    pub fn sets_out(&mut self, feet: Vec2, view: &Transform, margin: Vec2, dt: f32) -> bool {
        if !is_near(view, feet, THINK_MARGIN) {
            return false;
        }
        self.0 -= dt;
        if self.0 > 0.0 {
            return false;
        }
        self.0 += LOOK_PAUSE;
        is_near(view, feet + Vec2::new(0.0, 16.0), margin)
    }
}

/// `engineAudio`: a clip of the bank, its volume and pitch, and the distances at
/// which it begins to fade and is silent.
#[derive(Component, Debug, Clone)]
pub struct Engine {
    pub clip: u16,
    pub volume: f32,
    pub pitch: f32,
    pub near: f32,
    pub far: f32,
    pub runs: bool,
}

/// `Tank.PlayRollingClip`.
#[allow(clippy::type_complexity)]
pub fn sound_engines(
    mut commands: Commands,
    bank: Option<Res<SoundBank>>,
    settings: Option<Res<GameSettings>>,
    cameras: Query<&Transform, With<ParallaxCamera>>,
    mut engines: Query<(
        Entity,
        &Engine,
        &Transform,
        Has<AudioPlayer>,
        Option<&mut AudioSink>,
    )>,
) {
    let (Some(bank), Ok(camera)) = (bank, cameras.single()) else {
        return;
    };
    let scale = settings.map_or(1.0, |settings| settings.volume_scale());
    for (entity, engine, tf, sounds, sink) in &mut engines {
        if !engine.runs {
            if sounds {
                let mut vehicle = commands.entity(entity);
                vehicle.remove::<(AudioPlayer, PlaybackSettings, AudioSink)>();
            }
            continue;
        }
        let far = (tf.translation - camera.translation).truncate().length();
        let near = 1.0 - ((far - engine.near) / (engine.far - engine.near)).clamp(0.0, 1.0);
        let volume = Volume::Linear(engine.volume * near * scale);
        if let Some(mut sink) = sink {
            sink.set_volume(volume);
            sink.set_speed(engine.pitch);
        } else if !sounds {
            let clip = bank.bank[usize::from(engine.clip)].clone();
            let settings = PlaybackSettings::LOOP.with_volume(volume);
            commands
                .entity(entity)
                .insert((AudioPlayer::new(clip), settings.with_speed(engine.pitch)));
        }
    }
}
