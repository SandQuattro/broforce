//! Every hero does the same for each player: P1, and those who join him.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::Duration;

use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::time::TimeUpdateStrategy;
use bevy::window::PrimaryWindow;
use platformer_core::input::{InputDevice, LocalInputSlots};

use crate::app::headless;
use crate::assets::{bro_defs, names, picture_hash};
use crate::coop::{CoopPendingSwitches, CoopRoster, PlayerSlot};
use crate::doodads::{DoodadSprites, Mook, MookKind, spawn_mook_entity};
use crate::flow::MissionFail;
use crate::level::CampaignState;
use crate::menu::GameScreen;
use crate::terrain::TerrainGrid;

use super::*;

/// Melee, fire, and special of the two halves of the keyboard.
const KEYS: [[KeyCode; 3]; 2] = [
    [KeyCode::KeyV, KeyCode::KeyZ, KeyCode::KeyX],
    [KeyCode::KeyU, KeyCode::KeyT, KeyCode::KeyY],
];

/// What chance decides, or what belongs to the soldiers, the ground, and the panels.
const NOISE: [&str; 15] = [
    "blood",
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

struct Stage {
    app: App,
    slot: u8,
}

impl Stage {
    /// Two heroes after their landing, one of them is `bro`.
    fn with(bro: usize, slot: u8) -> Self {
        let mut app = headless();
        let tick = Duration::from_secs_f64(1.0 / 60.0);
        app.insert_resource(TimeUpdateStrategy::ManualDuration(tick));
        app.update();
        let world = app.world_mut();
        world.resource_mut::<CampaignState>().index = 0;
        world.insert_resource(CoopRoster::with_players(2, 1));
        world.insert_resource(LocalInputSlots {
            devices: [
                Some(InputDevice::Keyboard(0)),
                Some(InputDevice::Keyboard(1)),
                None,
                None,
            ],
        });
        world.resource_mut::<MissionFail>().restart = true;
        world.insert_resource(GameScreen::Playing);
        let mut stage = Self { app, slot };
        stage.run(400);
        let def = *bro_defs::by_id(bro).unwrap();
        let other = *bro_defs::by_id(0).unwrap();
        let world = stage.app.world_mut();
        let mut pending = world.resource_mut::<CoopPendingSwitches>();
        pending.queue(slot, def, false);
        pending.queue(1 - slot, other, false);
        stage
    }

    /// A full pocket, and a fresh soldier on each side.
    fn prepare(&mut self) {
        let world = self.app.world_mut();
        let mooks: Vec<Entity> = world
            .query_filtered::<Entity, With<Mook>>()
            .iter(world)
            .collect();
        for mook in mooks {
            world.despawn(mook);
        }
        self.run(30);
        let hero = self.hero();
        self.app
            .world_mut()
            .get_mut::<Player>(hero)
            .unwrap()
            .special_ammo = 3;
        let feet = self.feet();
        for side in [-64.0, 64.0] {
            let world = self.app.world_mut();
            world.resource_scope(|world, sprites: Mut<DoodadSprites>| {
                let at = feet + Vec2::X * side;
                spawn_mook_entity(
                    &mut world.commands(),
                    &sprites,
                    at,
                    MookKind::Regular,
                    false,
                    false,
                );
            });
            world.flush();
        }
        self.run(10);
    }

    fn run(&mut self, steps: usize) {
        for _ in 0..steps {
            self.app.update();
        }
    }

    fn hero(&mut self) -> Entity {
        let slot = self.slot;
        let world = self.app.world_mut();
        let mut heroes = world.query_filtered::<(Entity, Option<&PlayerSlot>), With<Player>>();
        let mine = |s: Option<&PlayerSlot>| s.copied().unwrap_or(PlayerSlot::P1).0 == slot;
        heroes.iter(world).find(|(_, s)| mine(*s)).unwrap().0
    }

    fn feet(&mut self) -> Vec2 {
        let hero = self.hero();
        let at = self.app.world().get::<Transform>(hero).unwrap();
        at.translation.truncate() - Vec2::Y * SPRITE_OFFSET_Y
    }

    fn key(&mut self, key: KeyCode, state: ButtonState) {
        let world = self.app.world_mut();
        let window = world
            .query_filtered::<Entity, With<PrimaryWindow>>()
            .single(world)
            .unwrap();
        world.write_message(KeyboardInput {
            key_code: key,
            logical_key: Key::Unidentified(bevy::input::keyboard::NativeKey::Unidentified),
            state,
            text: None,
            repeat: false,
            window,
        });
    }

    /// The pictures around the hero.
    fn pictures(&mut self, names: &mut HashMap<AssetId<Image>, u32>) -> Vec<u32> {
        let feet = self.feet();
        let world = self.app.world_mut();
        let mut all = world.query::<(&Sprite, &GlobalTransform, &InheritedVisibility)>();
        let images = world.resource::<Assets<Image>>();
        all.iter(world)
            .filter(|(sprite, at, vis)| {
                let d = (at.translation().truncate() - feet).abs();
                vis.get() && sprite.color.alpha() > 0.0 && d.x < 200.0 && d.y < 130.0
            })
            .filter_map(|(sprite, ..)| {
                let id = sprite.image.id();
                if let Some(&hash) = names.get(&id) {
                    return Some(hash);
                }
                let image = images.get(id)?;
                let hash = picture_hash(image.width(), image.height(), image.data.as_deref()?);
                names.insert(id, hash);
                Some(hash)
            })
            .collect()
    }

    fn sums(&mut self) -> String {
        let hero = self.hero();
        let world = self.app.world_mut();
        let ammo = world.get::<Player>(hero).unwrap().special_ammo;
        let alive = world
            .query::<&Mook>()
            .iter(world)
            .filter(|m| m.alive)
            .count();
        let solid: usize = {
            let grid = world.resource::<TerrainGrid>();
            grid.cells.iter().flatten().filter(|&&c| c != 0).count()
        };
        format!("ammo {ammo} mooks {alive} ground {solid}")
    }
}

/// What appears around the hero while he does the three things.
fn deeds(bro: usize, slot: u8) -> Vec<(String, BTreeMap<String, usize>)> {
    let mut out = vec![];
    let mut stage = Stage::with(bro, slot);
    let mut ids = HashMap::new();
    for (deed, name) in ["melee", "fire", "special"].into_iter().enumerate() {
        stage.prepare();
        let mut known: HashSet<u32> = HashSet::new();
        for _ in 0..40 {
            stage.run(1);
            known.extend(stage.pictures(&mut ids));
        }
        let key = KEYS[slot as usize][deed];
        let mut new: BTreeMap<String, usize> = BTreeMap::new();
        stage.key(key, ButtonState::Pressed);
        for step in 0..150 {
            if step == 70 {
                stage.key(key, ButtonState::Released);
            }
            stage.run(1);
            for hash in stage.pictures(&mut ids) {
                let name = names::of(hash);
                if !known.contains(&hash) && !NOISE.iter().any(|n| name.contains(n)) {
                    *new.entry(name).or_default() += 1;
                }
            }
        }
        out.push((format!("{name}: {}", stage.sums()), new));
    }
    out
}

#[test]
#[ignore = "prints what P2 lacks; to become an assertion with the fix"]
fn explore_slots() {
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..10 {
            scope.spawn(|| {
                loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(def) = bro_defs::BROS.get(i) else {
                        return;
                    };
                    let (one, two) = (deeds(def.id, 0), deeds(def.id, 1));
                    let mut text = format!("== {} {}\n", def.id, def.name);
                    for ((sum_a, a), (sum_b, b)) in one.iter().zip(&two) {
                        let lost: Vec<_> = a
                            .iter()
                            .filter(|(k, n)| b.get(*k).copied().unwrap_or(0) * 4 < **n && **n > 2)
                            .collect();
                        let added: Vec<_> = b
                            .iter()
                            .filter(|(k, n)| a.get(*k).copied().unwrap_or(0) * 4 < **n && **n > 2)
                            .collect();
                        text += &format!("  P1 {sum_a}\n  P2 {sum_b}\n");
                        if !lost.is_empty() {
                            text += &format!("     LOST {lost:?}\n");
                        }
                        if !added.is_empty() {
                            text += &format!("     ADDED {added:?}\n");
                        }
                    }
                    println!("{text}");
                }
            });
        }
    });
}
