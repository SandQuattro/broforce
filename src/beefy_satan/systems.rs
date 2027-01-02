use bevy::ecs::message::MessageCursor;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::blows::{Blows, Shell};
use crate::doodads::{BLIND_TIME, BlindPulse, DoodadSprites, HeroPlace, nearest, unit_in_reach};
use crate::final_bosses::FinalBossSprites;
use crate::fireballs::{FireKind, throw};
use crate::flame_worm::enemy_step;
use crate::force_field::{FieldArt, ForceField};
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::{Player, PlayerFeedback};
use crate::save::GameSettings;
use crate::terrain::TerrainGrid;
use crate::triggers::{LevelCue, TriggerRuntime, view_half};
use crate::vehicles::Engine;
use crate::vfx::{VfxEvent, emit_vfx};
use crate::weather::Weather;

use super::{MIDDLE, PICTURE, REACH, Satan, Stage};

/// What Satan acts upon.
#[derive(SystemParam)]
#[allow(clippy::type_complexity)]
pub struct Cave<'w, 's> {
    pub(super) commands: Commands<'w, 's>,
    pub(super) grid: ResMut<'w, TerrainGrid>,
    pub(super) fb: PlayerFeedback<'w>,
    pub(super) sprites: Option<Res<'w, DoodadSprites>>,
    pub(super) field_art: Option<Res<'w, FieldArt>>,
    pub(super) weather: Option<ResMut<'w, Weather>>,
    pub(super) triggers: Option<ResMut<'w, TriggerRuntime>>,
    pub(super) cues: Option<ResMut<'w, Messages<LevelCue>>>,
    cameras: Query<'w, 's, &'static Transform, (With<ParallaxCamera>, Without<Satan>)>,
    pub(super) fields: Query<
        'w,
        's,
        (&'static mut ForceField, &'static mut Transform),
        (Without<Satan>, Without<Player>, Without<ParallaxCamera>),
    >,
}

impl Cave<'_, '_> {
    pub(super) fn sound(&mut self, sound: Sfx) {
        emit_sfx(&mut self.fb.sfx, sound);
    }

    pub(super) fn show(&mut self, effect: VfxEvent) {
        emit_vfx(&mut self.fb.vfx, effect);
    }

    /// `SortOfFollow.Shake`.
    pub(super) fn shake(&mut self, strength: f32) {
        if let Some(shake) = self.fb.shake.as_deref_mut() {
            shake.add(0.9 * strength.sqrt());
        }
    }

    /// The middle and the half of the picture.
    pub(super) fn view(&self) -> Option<(Vec2, Vec2)> {
        let camera = self.cameras.single().ok()?;
        Some((camera.translation.truncate(), view_half(camera)))
    }

    /// `SortOfFollow.IsItSortOfVisible`.
    pub(super) fn shows(&self, at: Vec2, margin: Vec2) -> bool {
        self.view().is_none_or(|(middle, half)| {
            let gap = (at - middle).abs() - half - margin;
            gap.max_element() <= 0.0
        })
    }

    /// `ForceCameraToFollow`.
    pub(super) fn look_at(&mut self, feet: Vec2) {
        if let Some(triggers) = self.triggers.as_deref_mut() {
            triggers.boss_view = Some(feet + Vec2::new(0.0, 24.0));
        }
    }

    pub(super) fn throw(&mut self, kind: FireKind, at: Vec2, vel: Vec2) {
        throw(&mut self.commands, self.sprites.as_deref(), kind, at, vel);
    }
}

/// `SatanMiniboss.Damage`. Runs before `strike_fields`: a field that is there
/// takes the blows.
pub fn strike_satan(mut blows: Blows, mut satans: Query<(Entity, &mut Satan, &Transform)>) {
    for (entity, mut satan, tf) in &mut satans {
        let is_covered = satan.shield.is_some()
            || (satan.call.as_ref()).is_some_and(|(call, _)| call.is_out_of_reach())
            || satan.guard > 0.0;
        if satan.health <= 0 || is_covered {
            continue;
        }
        let shell = Shell {
            center: tf.translation.truncate() - PICTURE + MIDDLE,
            half: REACH,
            round: 0.0,
        };
        for (damage, pos) in blows.at_body(entity, satan.health, shell) {
            if matches!(satan.stage, Stage::Waits(_) | Stage::Rises(_)) {
                satan.finish_rise();
            }
            satan.health = (satan.health - damage).max(0);
            let effect = if satan.is_second {
                VfxEvent::FlamePuff { pos }
            } else {
                let vel = Vec2::new(0.0, 75.0);
                VfxEvent::BloodDrop { pos, vel }
            };
            emit_vfx(&mut blows.fb.vfx, effect);
        }
    }
}

/// `SatanMiniboss.Update`.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn fight_satan(
    time: Res<Time>,
    mut cave: Cave,
    settings: Option<Res<GameSettings>>,
    roster: Option<Res<crate::coop::CoopRoster>>,
    art: Option<Res<FinalBossSprites>>,
    hero: HeroPlace,
    mut cues: Local<MessageCursor<LevelCue>>,
    mut flashes: MessageReader<BlindPulse>,
    mut satans: Query<
        (&mut Satan, &mut Transform, &mut Sprite, &mut Engine),
        (Without<Player>, Without<ParallaxCamera>),
    >,
) {
    // `Map.DamageUnit` with more than 1000.
    let news = cave.cues.as_deref().map(|all| cues.read(all));
    let is_primed = news.is_some_and(|mut news| news.any(|cue| cue.kind == 23));
    let flashes: Vec<BlindPulse> = flashes.read().copied().collect();
    if is_primed {
        for (mut satan, ..) in &mut satans {
            satan.is_primed |= satan.shield.is_none();
        }
    }
    let Some(dt) = enemy_step(&cave.fb, &time) else {
        return;
    };
    let is_hard = settings.is_some_and(|settings| settings.mode.is_hard());
    let players = roster.as_deref().map_or(1, |r| r.joined_count());
    let heroes = hero.all_feet();
    for (mut satan, mut tf, mut sprite, mut voice) in &mut satans {
        let satan = &mut *satan;
        if !satan.coop_scaled {
            satan.coop_scaled = true;
            if players > 1 {
                let scaled = crate::boss_strikes::scale_coop_hp(satan.max_health, players, 0.20);
                satan.health = scaled;
                satan.max_health = scaled;
            }
        }
        let mut feet = tf.translation.truncate() - PICTURE;
        satan.age += dt;
        satan.is_hard = is_hard;
        satan.watch(&mut cave, feet, nearest(heroes.iter().copied(), feet));
        if flashes
            .iter()
            .any(|flash| unit_in_reach(flash.pos, Vec2::splat(flash.reach), feet, REACH))
        {
            satan.go_blind(BLIND_TIME * 0.5);
        }
        match satan.stage {
            Stage::Waits(_) | Stage::Rises(_) => satan.rise(&mut cave, feet, dt),
            Stage::Fights => satan.fight(&mut cave, feet, dt),
            Stage::Turns(_) => {
                let art = art.as_deref();
                if satan.turn(&mut cave, feet, dt) {
                    sprite.image = art.map_or_else(default, |art| art.satan_stage2.clone());
                }
            }
            Stage::Ends => satan.end(&mut cave, feet, dt, &mut voice),
        }
        satan.go(&mut cave, &mut feet, dt);
        if feet.y < -TILE && satan.stage != Stage::Ends {
            // `Gib(DamageType.OutOfBounds)`. Only the second sheet has the end.
            if !satan.is_second {
                sprite.image = art
                    .as_deref()
                    .map_or_else(default, |art| art.satan_stage2.clone());
                satan.is_second = true;
            }
            satan.start_end(&mut cave);
            satan.vel.y = 100.0;
        }
        satan.smoulder(&mut cave, feet, dt);
        satan.hold_field(&mut cave, feet, dt);
        satan.sing(&mut voice);
        sprite.rect = Some(satan.look(dt));
        sprite.flip_x = satan.facing < 0.0;
        (tf.translation.x, tf.translation.y) = (feet + PICTURE).into();
    }
}
