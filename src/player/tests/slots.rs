//! Every hero does the same for each player: P1, and those who join him.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use bevy::audio::AudioPlayer;
use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput, NativeKey};
use bevy::time::TimeUpdateStrategy;
use bevy::window::PrimaryWindow;
use platformer_core::input::{InputDevice, LocalInputSlots};

use crate::app::headless;
use crate::assets::bro_audio::{ALL_CLIPS, BRO_AUDIO};
use crate::assets::{bro_defs, names, picture_hash};
use crate::coop::{CoopPendingSwitches, CoopRoster, PlayerSlot};
use crate::doodads::{DoodadSprites, Mook, MookKind, spawn_mook_entity};
use crate::flow::MissionFail;
use crate::level::CampaignState;
use crate::menu::GameScreen;

use super::*;

const DEEDS: [&str; 3] = ["melee", "fire", "special"];

/// The keys of these deeds on the two halves of the keyboard.
const KEYS: [[KeyCode; 3]; 2] = [
    [KeyCode::KeyV, KeyCode::KeyZ, KeyCode::KeyX],
    [KeyCode::KeyU, KeyCode::KeyT, KeyCode::KeyY],
];

/// What chance decides, and what belongs to the soldiers, the ground, and the panels.
const NOISE: [&str; 18] = [
    "parallax",
    "clouds",
    "blood",
    "bubble_strip",
    "flesh",
    "terrain/",
    "decor/",
    "avatar",
    "icon_",
    "clamation",
    "question",
    "foot_poof",
    "dirt_bit",
    "stun_stars",
    "hud_lives",
    "shrapnel",
    "headless",
    "gibs",
];

/// The panels of the players follow the camera.
const Z_PANELS: f32 = 400.0;

/// What a hero did.
struct Deed {
    /// The ammo that is left.
    ammo: u8,
    /// The pictures that appeared around him.
    pictures: BTreeMap<String, usize>,
    sounds: BTreeSet<String>,
}

/// The sounds of the voice and of the weapons of this bro.
fn clips_of(bro: usize) -> BTreeSet<String> {
    let of = &BRO_AUDIO[bro];
    let blows = [of.attack, of.special, of.special2, of.melee, of.miss];
    let voice = [of.dash, of.throw, of.defend, of.death, of.effort, of.yeah];
    let clips = blows.into_iter().chain(voice).chain([of.flex]).flatten();
    let files = clips.map(|clip| ALL_CLIPS[usize::from(*clip)].to_string());
    files.collect()
}

/// The first level with two players on it.
struct Stage {
    app: App,
    /// Who is watched.
    slot: u8,
    /// Where he starts every deed.
    place: Vec3,
}

impl Stage {
    /// Both heroes are on the ground; the watched one is `bro`.
    fn with(bro: usize, slot: u8) -> Self {
        let mut app = headless();
        let tick = Duration::from_secs_f64(1.0 / 60.0);
        app.insert_resource(TimeUpdateStrategy::ManualDuration(tick));
        app.update();
        let world = app.world_mut();
        world.resource_mut::<CampaignState>().index = 0;
        world.insert_resource(CoopRoster::with_players(2, 1));
        let [one, two] = [0, 1].map(|half| Some(InputDevice::Keyboard(half)));
        world.insert_resource(LocalInputSlots {
            devices: [one, two, None, None],
        });
        world.resource_mut::<MissionFail>().restart = true;
        world.insert_resource(GameScreen::Playing);
        let place = Vec3::ZERO;
        let mut stage = Self {
            app,
            slot: 0,
            place,
        };
        stage.run(400);
        stage.place = stage.at();
        stage.slot = slot;
        let world = stage.app.world_mut();
        let mut pending = world.resource_mut::<CoopPendingSwitches>();
        pending.queue(slot, *bro_defs::by_id(bro).unwrap(), false);
        pending.queue(1 - slot, *bro_defs::by_id(0).unwrap(), false);
        stage
    }

    fn run(&mut self, steps: usize) {
        for _ in 0..steps {
            self.app.update();
        }
    }

    /// Nobody dies, the pocket is full, and a fresh soldier stands on each side.
    fn prepare(&mut self) {
        let world = self.app.world_mut();
        let mut mooks = world.query_filtered::<Entity, With<Mook>>();
        for mook in mooks.iter(world).collect::<Vec<_>>() {
            world.despawn(mook);
        }
        for mut life in world.query::<&mut PlayerLife>().iter_mut(world) {
            life.invuln = f32::MAX;
        }
        let (hero, place) = (self.hero(), self.place);
        let world = self.app.world_mut();
        world.get_mut::<Transform>(hero).unwrap().translation = place;
        self.run(30);
        let world = self.app.world_mut();
        world.get_mut::<Player>(hero).unwrap().special_ammo = 3;
        world.resource_scope(|world, sprites: Mut<DoodadSprites>| {
            for side in [-64.0, 64.0] {
                let at = place.truncate() + Vec2::new(side, -SPRITE_OFFSET_Y);
                let mut commands = world.commands();
                spawn_mook_entity(&mut commands, &sprites, at, MookKind::Regular, false, false);
            }
        });
        world.flush();
        // They stand and do not shoot.
        for mut mook in world.query::<&mut Mook>().iter_mut(world) {
            mook.stun = f32::MAX;
        }
        self.run(10);
    }

    fn hero(&mut self) -> Entity {
        let slot = self.slot;
        let world = self.app.world_mut();
        let mut heroes = world.query_filtered::<(Entity, Option<&PlayerSlot>), With<Player>>();
        let mine = |s: Option<&PlayerSlot>| s.copied().unwrap_or(PlayerSlot::P1).0 == slot;
        heroes.iter(world).find(|(_, s)| mine(*s)).unwrap().0
    }

    fn at(&mut self) -> Vec3 {
        let hero = self.hero();
        self.app.world().get::<Transform>(hero).unwrap().translation
    }

    fn key(&mut self, key: KeyCode, state: ButtonState) {
        let world = self.app.world_mut();
        let mut windows = world.query_filtered::<Entity, With<PrimaryWindow>>();
        let window = windows.single(world).unwrap();
        world.write_message(KeyboardInput {
            key_code: key,
            logical_key: Key::Unidentified(NativeKey::Unidentified),
            state,
            text: None,
            repeat: false,
            window,
        });
    }

    /// The pictures around the hero.
    fn pictures(&mut self, seen: &mut HashMap<AssetId<Image>, u32>) -> Vec<(Entity, u32)> {
        let hero = self.at().truncate();
        let world = self.app.world_mut();
        let mut all = world.query::<(Entity, &Sprite, &GlobalTransform, &InheritedVisibility)>();
        let images = world.resource::<Assets<Image>>();
        all.iter(world)
            .filter(|(_, sprite, at, vis)| {
                let at = at.translation();
                let d = (at.truncate() - hero).abs();
                let is_shown = vis.get() && sprite.color.alpha() > 0.0 && at.z < Z_PANELS;
                is_shown && d.x < 200.0 && d.y < 130.0
            })
            .filter_map(|(entity, sprite, ..)| {
                let id = sprite.image.id();
                if let Some(&hash) = seen.get(&id) {
                    return Some((entity, hash));
                }
                let image = images.get(id)?;
                let hash = picture_hash(image.width(), image.height(), image.data.as_deref()?);
                seen.insert(id, hash);
                Some((entity, hash))
            })
            .collect()
    }

    /// The clips that play now.
    fn sounds(&mut self) -> impl Iterator<Item = String> {
        let world = self.app.world_mut();
        let mut all = world.query::<&AudioPlayer>();
        let paths = all.iter(world).filter_map(|player| player.0.path());
        let files = paths.map(|path| path.path().to_string_lossy().into_owned());
        files.collect::<Vec<_>>().into_iter()
    }

    /// He holds the key for a while.
    fn deed(&mut self, key: KeyCode, seen: &mut HashMap<AssetId<Image>, u32>) -> Deed {
        self.prepare();
        let mut known = HashSet::new();
        for _ in 0..20 {
            self.run(1);
            known.extend(self.pictures(seen));
        }
        let world = self.app.world_mut();
        let mut old = world.query_filtered::<Entity, With<AudioPlayer>>();
        for sound in old.iter(world).collect::<Vec<_>>() {
            world.despawn(sound);
        }
        let (mut pictures, mut sounds) = (BTreeMap::new(), BTreeSet::new());
        self.key(key, ButtonState::Pressed);
        for step in 0..150 {
            if step == 70 {
                self.key(key, ButtonState::Released);
            }
            self.run(1);
            for picture in self.pictures(seen) {
                let name = names::of(picture.1);
                if !known.contains(&picture) && !NOISE.iter().any(|n| name.contains(n)) {
                    *pictures.entry(name).or_default() += 1;
                }
            }
            sounds.extend(self.sounds());
        }
        let hero = self.hero();
        let ammo = self.app.world().get::<Player>(hero).unwrap().special_ammo;
        Deed {
            ammo,
            pictures,
            sounds,
        }
    }
}

/// What the hero does for the player of the slot.
fn deeds(bro: usize, slot: u8) -> [Deed; 3] {
    let mut stage = Stage::with(bro, slot);
    let mut seen = HashMap::new();
    KEYS[slot as usize].map(|key| stage.deed(key, &mut seen))
}

/// What one of them shows for a while and the other never does.
fn lacks(one: &Deed, two: &Deed) -> Vec<String> {
    let shown = one.pictures.iter().filter(|(_, n)| **n > 2);
    let lost = shown.filter(|(name, _)| !two.pictures.contains_key(*name));
    lost.map(|(name, n)| format!("{name} x{n}")).collect()
}

#[test]
fn every_hero_does_the_same_for_every_player() {
    let next = AtomicUsize::new(0);
    let differences = std::sync::Mutex::new(vec![]);
    let compare = |def: &BroDef| {
        let (one, two) = (deeds(def.id, 0), deeds(def.id, 1));
        // The other player is always Rambro.
        let own = clips_of(def.id);
        let others: BTreeSet<_> = clips_of(0).difference(&own).cloned().collect();
        for (what, (one, two)) in DEEDS.iter().zip(one.iter().zip(&two)) {
            let (lost, extra) = (lacks(one, two), lacks(two, one));
            let is_loud = |deed: &Deed| !deed.sounds.is_disjoint(&own);
            let foreign: Vec<_> = two.sounds.intersection(&others).collect();
            let same_voice = is_loud(one) == is_loud(two) && foreign.is_empty();
            if one.ammo != two.ammo || !lost.is_empty() || !extra.is_empty() || !same_voice {
                differences.lock().unwrap().push(format!(
                    "{:2} {} {what}: ammo {} and {}, only P1 {lost:?}, only P2 {extra:?}, \
                     P2 sounds like Rambro {foreign:?}, heard {} and {}",
                    def.id,
                    def.name,
                    one.ammo,
                    two.ammo,
                    is_loud(one),
                    is_loud(two)
                ));
            }
        }
    };
    std::thread::scope(|scope| {
        for _ in 0..10 {
            scope.spawn(|| {
                while let Some(def) = bro_defs::BROS.get(next.fetch_add(1, Ordering::Relaxed)) {
                    compare(def);
                }
            });
        }
    });
    let mut differences = differences.into_inner().unwrap();
    differences.sort();
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}
