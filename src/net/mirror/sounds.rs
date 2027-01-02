//! What the host hears: every clip that plays, as loud and as fast as with him.

use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};

use bevy::audio::{AudioPlayer, AudioSink, AudioSinkPlayback, PlaybackMode, Volume};
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use super::parts::{Birth, Kind, Sound};
use super::show::Mirrored;
use super::store::Receiver;
use crate::save::GameSettings;

/// A sound of the host that ends stops a bit later here, where it may have begun late.
const GRACE: f64 = 0.25;
/// Who comes later does not hear what began before.
const FRESH: f64 = 0.5;

/// The sounds of the host.
#[derive(SystemParam)]
#[allow(clippy::type_complexity)]
pub struct Ears<'w, 's> {
    settings: Option<Res<'w, GameSettings>>,
    sounds: Query<
        'w,
        's,
        (
            Entity,
            &'static AudioPlayer,
            &'static PlaybackSettings,
            Option<&'static AudioSink>,
        ),
    >,
}

/// A sound and the path of its clip among the assets, without its ending.
pub struct Heard {
    pub entity: Entity,
    pub path: String,
    /// Seconds.
    pub age: f64,
    /// Without its birth and the number of its clip.
    pub sound: Sound,
}

impl Ears<'_, '_> {
    pub fn heard(&self) -> impl Iterator<Item = Heard> {
        let scale = loudness(self.settings.as_deref());
        self.sounds
            .iter()
            .filter_map(move |(entity, player, settings, sink)| {
                let path = player.0.path()?.path().with_extension("");
                let path = path.to_string_lossy();
                let volume = sink.map_or(settings.volume, |sink| sink.volume());
                Some(Heard {
                    entity,
                    path: path.strip_prefix("local/").unwrap_or(&path).to_owned(),
                    age: sink.map_or(0.0, |sink| sink.position().as_secs_f64()),
                    sound: Sound {
                        birth: Birth::default(),
                        clip: 0,
                        is_loop: matches!(settings.mode, PlaybackMode::Loop),
                        volume: volume.to_linear() / scale,
                        speed: sink.map_or(settings.speed, |sink| sink.speed()),
                        is_paused: sink.map_or(settings.paused, |sink| sink.is_paused()),
                    },
                })
            })
    }
}

fn loudness(settings: Option<&GameSettings>) -> f32 {
    settings.map_or(1.0, |settings| settings.volume_scale())
}

struct Playing {
    /// `None` if it began too long ago.
    entity: Option<Entity>,
    is_loop: bool,
}

/// The sounds of the host on the client.
#[derive(Default)]
pub struct Speaker {
    /// By the numbers of their births.
    playing: HashMap<u32, Playing>,
    /// Those that the host does not hear any more, and when they stop here.
    ending: Vec<(Entity, f64)>,
}

impl Speaker {
    pub fn play(
        &mut self,
        world: &mut World,
        clips: &HashMap<u16, Handle<AudioSource>>,
        receiver: &mut Receiver,
        time: f64,
    ) {
        let scale = loudness(world.get_resource());
        let mut heard = HashSet::new();
        for (_, entry) in receiver.entries() {
            if Kind::of(entry) != Some(Kind::Sound) {
                continue;
            }
            let Some(sound) = Sound::read(entry) else {
                continue;
            };
            heard.insert(sound.birth.number);
            let is_loop = sound.is_loop;
            if let Entry::Vacant(place) = self.playing.entry(sound.birth.number) {
                // Otherwise its path is still on the way.
                let Some(clip) = clips.get(&sound.clip) else {
                    continue;
                };
                let is_fresh = is_loop || time - sound.birth.at < FRESH;
                let entity = is_fresh.then(|| {
                    let settings = match is_loop {
                        true => PlaybackSettings::LOOP,
                        false => PlaybackSettings::DESPAWN,
                    };
                    let player = AudioPlayer::new(clip.clone());
                    world.spawn((Mirrored, player, settings)).id()
                });
                place.insert(Playing { entity, is_loop });
            }
            if let Some(entity) = self.playing[&sound.birth.number].entity {
                tune(world, entity, sound, scale);
            }
        }
        for (_, old) in self.playing.extract_if(|id, _| !heard.contains(id)) {
            let Some(entity) = old.entity else { continue };
            if old.is_loop {
                world.try_despawn(entity).ok();
            } else {
                self.ending.push((entity, time + GRACE));
            }
        }
        self.ending.retain(|(entity, at)| {
            let stays = time < *at;
            if !stays {
                world.try_despawn(*entity).ok();
            }
            stays
        });
    }

    /// Silence.
    pub fn stop(&mut self, world: &mut World) {
        let playing = self.playing.drain().filter_map(|(_, old)| old.entity);
        let ending = self.ending.drain(..).map(|(entity, _)| entity);
        for entity in playing.chain(ending) {
            world.try_despawn(entity).ok();
        }
    }
}

/// Before its clip is loaded, a sound has only its settings.
fn tune(world: &mut World, entity: Entity, sound: Sound, scale: f32) {
    let volume = Volume::Linear(sound.volume * scale);
    if let Some(mut sink) = world.get_mut::<AudioSink>(entity) {
        sink.set_volume(volume);
        sink.set_speed(sound.speed);
        match sound.is_paused {
            true => sink.pause(),
            false => sink.play(),
        }
    } else if let Some(mut settings) = world.get_mut::<PlaybackSettings>(entity) {
        settings.volume = volume;
        settings.speed = sound.speed;
        settings.paused = sound.is_paused;
    }
}
