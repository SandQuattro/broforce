//! Level 1 gameplay doodads: cages, checkpoints, PureEvil (Satan) and Mooks.
//!
//! Sprites come from the original prefab compositions:
//! - `blockPrefabCage` (`CageBig` + `Hobro` + `SaveMe`) and its broken variant.
//! - `checkPointPrefab` (`FlagPole` + 33-frame `Flag` sheet, hidden until use).
//! - `satan` (`BROVIL_anim`, idle + laugh frames 17..20).
//! - `mook` (`mook2_anim` + `mook_gun_anim`).

#![allow(clippy::type_complexity)]

use std::collections::HashMap;

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use crate::acid::{self, Acid, AcidSprites};
use crate::alarms::{Guard, Thought};
use crate::assets::HudSprites;
use crate::assets::decor_prefabs::TOWER_FLAG;
use crate::assets::{L1TerrainSprites, read_rgba_file, rgba_to_image};
use crate::audio::{Sfx, emit_sfx};
use crate::beehive::{hang_beehive, is_beehive};
use crate::beheading::{HEADSMAN, HeadlessSprites, Victim, Wound, tear_head_off, wound};
use crate::blows::{Blows, Shell};
use crate::bone_worm::bury_bone_worm;
use crate::boomer::{self, Bursting, Wobble};
use crate::brotality::Brotality;
use crate::cutscene::{CutsceneQueue, CutsceneState, SeenIntros};
use crate::decor::{TOWER, layer, perch_gulls, raise_towers, sheets, spawn_decor};
use crate::dogs::{CorpseEater, Feast, Growing};
use crate::doors::{HALF_WIDTH, door_on_way};
use crate::drill_carrier::ground_below;
use crate::eggs;
use crate::exit_portal::spawn_exit_portal;
use crate::extraction::ExtractionState;
use crate::face_hugger::{Dangling, Leap, cling};
use crate::gore;
use crate::hanging::{Strung, chance, hang_over_pit, is_frozen};
use crate::hell_air::place_decoration;
use crate::hell_brute::Brute;
use crate::hud::HudLivesText;
use crate::idle::Idle;
use crate::level::{Doodad, LevelData, RestartPoint};
use crate::lost_soul::{self, DeadSoul, LostSoul};
use crate::melter;
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::bros::flame_wall::HELL_FLAME;
use crate::player::parachute::Parachute;
use crate::player::rider::OnBack;
use crate::player::{
    ActiveBroDef, BroUnlocks, Bullet, KNIFE, PendingBroSwitch, Player, PlayerIntro, PlayerLife,
    PlayerLives, SPRITE_OFFSET_Y, Z_PLAYER, end_shot, knife_gap, next_bro_def, reset_to_spawn,
    ring_at_wall,
};
use crate::roofs::{self, BOARDS, is_roof};
use crate::scout::{Led, Scout, enlist};
use crate::spikes::Impaled;
use crate::terrain::{
    TerrainGrid, collides_solid_centered, move_and_collide, standing_on_solid,
    sweep_hit_solid_cell, sweep_solid_centered,
};
use crate::undead::{Rising, Undead, is_silent, lay_undead};
use crate::undead_bomber::{CHARGE_TIME, Fuse, blow_up};
use crate::vehicles::is_near;
use crate::vfx::{
    BlockDebrisKind, DustKind, LAND_DUST_MIN_FALL, VfxEvent, emit_vfx, foot_dust, puff_dust,
    run_dust,
};
use crate::villagers::{
    ACTIVE_MARGIN, Credit, Villager, VillagerSprites, Z_BUBBLE, place_captive, place_villager,
};
use crate::warlock::Lifted;

pub const Z_DOODAD: f32 = -120.0;
/// The bars are before the units.
const Z_CAGE: f32 = layer(-10.0);
/// `zOffset`: every enemy is behind the hero, the bosses at `Z_ENEMY + 4.8` too.
pub const Z_ENEMY: f32 = -96.0;
pub const Z_ENEMY_BULLET: f32 = -84.0;

const FLAG_FRAME_W: f32 = 26.0;
const FLAG_FRAME_H: f32 = 32.0;
const FLAG_FRAMES: usize = 33;
const FLAG_RAISE_SPEED: f32 = 130.0;
const FLAG_FRAME_TIME: f32 = 0.027;
const FLAG_RAISE: f32 = 32.0;
/// The centre of the raised flag of an ordinary checkpoint.
const FLAG_AT: [f32; 2] = [13.0, 26.0];

pub(crate) const MOOK_HALF: Vec2 = Vec2::new(5.0, 9.5);
pub(crate) const MOOK_GRAVITY: f32 = 1100.0;
pub(crate) const MOOK_MAX_FALL: f32 = -400.0;
const CORPSE_LIFE: f32 = 12.0;
/// The blast of a `MookSuicide` and of a `MookJetpack`.
pub(crate) const SUICIDE_DAMAGE: i32 = 9;
/// `frictionM`.
const CORPSE_FRICTION: f32 = 10.0;
/// The boxes of a swing live shorter than this.
const FRESH_BODY_TIME: f32 = 0.25;
const ENEMY_BULLET_SPEED: f32 = 170.0;
const ENEMY_BULLET_LIFE: f32 = 1.1;

// Cage bars bounds (32x32) with a little margin for Hobro at the bottom.
const CAGE_HALF: Vec2 = Vec2::new(16.0, 17.0);
const SAVEME_FRAMES: usize = 23;
const SAVEME_FRAME_W: f32 = 32.0;
const SAVEME_FRAME_H: f32 = 32.0;
const SAVEME_INTERVAL: f32 = 1.5;
const SAVEME_POP_TIME: f32 = 0.6;

/// Extra sprite handles for gameplay doodads, enemies, hazards, and vehicles.
#[derive(Resource, Clone, Default)]
pub struct DoodadSprites {
    pub satan: Handle<Image>,
    pub mook_body: Handle<Image>,
    pub mook_gun: Handle<Image>,
    pub mook_suicide: Handle<Image>,
    pub mook_big: Handle<Image>,
    pub mook_big_gun: Handle<Image>,
    pub mook_dog: Handle<Image>,
    pub mook_shield: Handle<Image>,
    pub mook_scout: Handle<Image>,
    /// Without his binoculars.
    pub mook_scout_disarmed: Handle<Image>,
    pub rambro_face: Handle<Image>,
    pub alarm_bubble: Handle<Image>,
    pub mook_grenadier: Handle<Image>,
    pub mook_bazooka: Handle<Image>,
    pub mook_bazooka_gun: Handle<Image>,
    pub mook_jetpack: Handle<Image>,
    pub enemy_rocket: Handle<Image>,
    pub mook_tank_chassis: Handle<Image>,
    /// By [`crate::enemies::TankKind`].
    pub mook_tank_turrets: [Handle<Image>; 2],
    pub zipline_point: Handle<Image>,
    pub mook_truck: Handle<Image>,
    pub mook_kopter: Handle<Image>,
    pub land_mine: Handle<Image>,
    pub mine_sign: Handle<Image>,
    pub spikes: Handle<Image>,
    pub spikes_front: Handle<Image>,
    pub hell_spikes: Handle<Image>,
    pub hell_spikes_front: Handle<Image>,
    /// Of the jungle, the desert, and the cities.
    pub doors: [Handle<Image>; 3],
    pub mook_parachute: Handle<Image>,
    pub propane_barrel: Handle<Image>,
    pub bullet: Handle<Image>,
    pub saveme_sheet: Handle<Image>,
    pub hobro_sheet: Handle<Image>,
    pub mook_skinless: Handle<Image>,
    pub mook_skinless_gun: Handle<Image>,
    pub mook_undead: Handle<Image>,
    pub mook_undead_gun: Handle<Image>,
    pub mega_dog: Handle<Image>,
    pub hell_dog: Handle<Image>,
    pub hell_dog_egg: Handle<Image>,
    pub undead_bomber: Handle<Image>,
    pub warlock: Handle<Image>,
    pub warlock_spell: Handle<Image>,
    pub warlock_portal: Handle<Image>,
    pub hell_boomer: Handle<Image>,
    pub soul_catcher: Handle<Image>,
    pub hell_brute: Handle<Image>,
    pub hell_brute_gun: Handle<Image>,
    pub lost_soul: Handle<Image>,
    pub flame_worm_head: Handle<Image>,
    pub flame_worm: Handle<Image>,
    pub bone_worm_head: Handle<Image>,
    /// By the heat, and the destroyed one.
    pub bone_worm: [Handle<Image>; 5],
    pub worm_fireball: Handle<Image>,
    pub fall_cross: Handle<Image>,
    pub heavy_shell: Handle<Image>,
    pub vomit: Handle<Image>,
    pub slime_drop: Handle<Image>,
    pub egg: Handle<Image>,
    pub acid_egg: Handle<Image>,
    pub acid_egg_warning: Handle<Image>,
    pub maggot: Handle<Image>,
    pub maggot_small: Handle<Image>,
    pub bro_in_acid: Handle<Image>,
    pub bro_melting: Handle<Image>,
    pub alien_facehugger: Handle<Image>,
    pub alien_xenomorph: Handle<Image>,
    pub alien_brute: Handle<Image>,
    pub alien_melter: Handle<Image>,
    pub alien_mosquito: Handle<Image>,
    pub rope: Handle<Image>,
    pub rope_end: Handle<Image>,
    pub chain: Handle<Image>,
    pub corpse_cages: Handle<Image>,
    pub saw_blade: Handle<Image>,
    pub saw_blade_broken: Handle<Image>,
    pub beehive: Handle<Image>,
    pub beehive_rope: Handle<Image>,
    pub motorbike: Handle<Image>,
    pub drill_carrier: Handle<Image>,
    pub drill_top: Handle<Image>,
    pub drill_top_bloody: Handle<Image>,
    pub blimp: Handle<Image>,
    pub blimp_balloon: Handle<Image>,
    pub soul_turret: Handle<Image>,
    pub soul_turret_motor: Handle<Image>,
    pub soul_turret_wall: Handle<Image>,
    pub villagers: VillagerSprites,
    pub ammo: crate::ammo_box::AmmoSprites,
    pub headless: HeadlessSprites,
    pub acid: AcidSprites,
    pub hell_smoke: Handle<Image>,
    pub bone_torches: Handle<Image>,
    pub blood_pool: Handle<Image>,
    pub torture_devices: Handle<Image>,
    pub seagull: Handle<Image>,
    pub decor: HashMap<&'static str, Handle<Image>>,
}

impl DoodadSprites {
    /// A sheet of the breakable decorations.
    pub fn decor(&self, sheet: &str) -> Handle<Image> {
        self.decor.get(sheet).cloned().unwrap_or_default()
    }

    /// The sheet of an enemy, alive and dead.
    pub fn body(&self, who: impl Into<Victim>) -> &Handle<Image> {
        let who = who.into();
        let kind = who.kind;
        if let (true, Some(sheet)) = (who.headless, self.headless.body(kind)) {
            return sheet;
        }
        match kind {
            MookKind::Regular | MookKind::RiotShield => &self.mook_body,
            MookKind::Suicide => &self.mook_suicide,
            MookKind::BigGuy => &self.mook_big,
            MookKind::Scout if who.disarmed => &self.mook_scout_disarmed,
            MookKind::Scout => &self.mook_scout,
            MookKind::Dog => &self.mook_dog,
            MookKind::Grenadier => &self.mook_grenadier,
            MookKind::Bazooka => &self.mook_bazooka,
            MookKind::Jetpack => &self.mook_jetpack,
            MookKind::Skinless => &self.mook_skinless,
            MookKind::Undead => &self.mook_undead,
            MookKind::MegaDog => &self.mega_dog,
            MookKind::HellDog => &self.hell_dog,
            MookKind::UndeadBomber => &self.undead_bomber,
            MookKind::Warlock => &self.warlock,
            MookKind::HellBoomer => &self.hell_boomer,
            MookKind::SoulCatcher => &self.soul_catcher,
            MookKind::HellBigGuy => &self.hell_brute,
            MookKind::LostSoul => &self.lost_soul,
            MookKind::AlienFaceHugger => &self.alien_facehugger,
            MookKind::AlienXenomorph => &self.alien_xenomorph,
            MookKind::AlienBrute => &self.alien_brute,
            MookKind::AlienMelter => &self.alien_melter,
            MookKind::AlienMosquito => &self.alien_mosquito,
            MookKind::Villager(look) => self.villagers.body(look),
        }
    }

    pub fn load(root: &std::path::Path, images: &mut Assets<Image>) -> Self {
        let load = |rel: &str, images: &mut Assets<Image>| -> Handle<Image> {
            let path = root.join(rel);
            match read_rgba_file(&path) {
                Ok((w, h, px)) => images.add(rgba_to_image(w, h, px, false)),
                Err(err) => {
                    error!(%err);
                    images.add(rgba_to_image(2, 2, [255, 0, 255, 255].repeat(4), false))
                }
            }
        };
        let load_opt =
            |rel: &str, images: &mut Assets<Image>, fallback: &Handle<Image>| -> Handle<Image> {
                let path = root.join(rel);
                match read_rgba_file(&path) {
                    Ok((w, h, px)) => images.add(rgba_to_image(w, h, px, false)),
                    Err(_) => fallback.clone(),
                }
            };
        let mook_body = load("enemies/mook_body.rgba", images);
        let mook_dog = load("props/mook_dog.rgba", images);
        let mook_gun = load("enemies/mook_gun.rgba", images);
        Self {
            satan: load("enemies/satan_body.rgba", images),
            mook_skinless: load_opt("biomes/enemies/mook_skinless.rgba", images, &mook_body),
            mook_skinless_gun: load_opt("biomes/enemies/mook_skinless_gun.rgba", images, &mook_gun),
            mook_undead: load("biomes/enemies/mook_undead.rgba", images),
            mook_undead_gun: load("biomes/enemies/mook_undead_gun.rgba", images),
            mega_dog: load("biomes/enemies/mega_dog.rgba", images),
            hell_dog: load("biomes/enemies/hell_dog.rgba", images),
            hell_dog_egg: load("biomes/enemies/hell_dog_egg.rgba", images),
            undead_bomber: load("biomes/enemies/undead_bomber.rgba", images),
            warlock: load("biomes/enemies/warlock.rgba", images),
            warlock_spell: load("biomes/enemies/warlock_spell.rgba", images),
            warlock_portal: load("biomes/enemies/warlock_portal.rgba", images),
            hell_boomer: load("biomes/enemies/hell_boomer.rgba", images),
            soul_catcher: load("biomes/enemies/soul_catcher.rgba", images),
            hell_brute: load("biomes/enemies/hell_brute.rgba", images),
            hell_brute_gun: load("biomes/enemies/hell_brute_gun.rgba", images),
            lost_soul: load("biomes/enemies/hell_lost_soul.rgba", images),
            flame_worm_head: load("biomes/enemies/flame_worm_head.rgba", images),
            flame_worm: load("biomes/enemies/flame_worm.rgba", images),
            bone_worm_head: load("biomes/enemies/bone_worm_head.rgba", images),
            bone_worm: ["", "_1", "_2", "_3", "_destroyed"]
                .map(|look| load(&format!("biomes/enemies/bone_worm{look}.rgba"), images)),
            worm_fireball: load("biomes/enemies/worm_fireball.rgba", images),
            fall_cross: load("biomes/interactive/bombardment_cross.rgba", images),
            heavy_shell: load("biomes/interactive/heavy_shell.rgba", images),
            vomit: load("biomes/enemies/vomit.rgba", images),
            slime_drop: load("biomes/enemies/slime_drop.rgba", images),
            egg: load("biomes/enemies/alien_egg.rgba", images),
            acid_egg: load("biomes/enemies/alien_egg_explosive.rgba", images),
            acid_egg_warning: load("biomes/enemies/alien_egg_warning.rgba", images),
            maggot: load("biomes/enemies/maggot.rgba", images),
            maggot_small: load("biomes/enemies/maggot_small.rgba", images),
            bro_in_acid: load("biomes/enemies/bro_in_acid.rgba", images),
            bro_melting: load("biomes/enemies/bro_melting.rgba", images),
            alien_facehugger: load_opt("biomes/enemies/alien_facehugger.rgba", images, &mook_dog),
            alien_xenomorph: load_opt("biomes/enemies/alien_xenomorph.rgba", images, &mook_body),
            alien_brute: load_opt("biomes/enemies/alien_brute.rgba", images, &mook_body),
            alien_melter: load_opt("biomes/enemies/alien_melter.rgba", images, &mook_body),
            alien_mosquito: load_opt("biomes/enemies/alien_mosquito.rgba", images, &mook_body),
            rope: load("hanging/rope.rgba", images),
            rope_end: load("hanging/rope_end.rgba", images),
            chain: load("hanging/chain.rgba", images),
            corpse_cages: load("hanging/cages.rgba", images),
            saw_blade: load("biomes/interactive/saw_blade.rgba", images),
            saw_blade_broken: load("biomes/interactive/saw_blade_broken.rgba", images),
            beehive: load("biomes/interactive/beehive.rgba", images),
            beehive_rope: load("biomes/interactive/beehive_rope.rgba", images),
            motorbike: load("biomes/interactive/motorbike.rgba", images),
            drill_carrier: load("biomes/interactive/drill_carrier.rgba", images),
            drill_top: load("biomes/interactive/drill_top.rgba", images),
            drill_top_bloody: load("biomes/interactive/drill_top_bloody.rgba", images),
            blimp: load("biomes/interactive/blimp.rgba", images),
            blimp_balloon: load("biomes/interactive/blimp_balloon.rgba", images),
            soul_turret: load("biomes/interactive/soul_turret.rgba", images),
            soul_turret_motor: load("biomes/interactive/soul_turret_motor.rgba", images),
            soul_turret_wall: load("biomes/interactive/soul_turret_wall.rgba", images),
            villagers: VillagerSprites::load(|path| load(path, images)),
            ammo: crate::ammo_box::AmmoSprites::load(|path| load(path, images)),
            headless: HeadlessSprites::load(|path| load(path, images)),
            acid: AcidSprites::load(|path| load(path, images)),
            hell_smoke: load("biomes/interactive/hell_smoke.rgba", images),
            bone_torches: load("biomes/interactive/bone_torches.rgba", images),
            blood_pool: load("biomes/interactive/blood_pool.rgba", images),
            torture_devices: load("biomes/interactive/torture_devices.rgba", images),
            seagull: load("biomes/interactive/seagull.rgba", images),
            decor: sheets()
                .into_iter()
                .map(|sheet| (sheet, load(sheet, images)))
                .collect(),
            mook_body,
            mook_gun,
            mook_suicide: load("props/mook_suicide.rgba", images),
            mook_big: load("props/mook_big.rgba", images),
            mook_big_gun: load("props/mook_big_gun.rgba", images),
            mook_dog,
            mook_shield: load("props/mook_shield.rgba", images),
            mook_scout: load("props/mook_scout.rgba", images),
            mook_scout_disarmed: load("props/mook_scout_disarmed.rgba", images),
            rambro_face: load("props/rambro_face.rgba", images),
            alarm_bubble: load("biomes/interactive/alarm_bubble.rgba", images),
            mook_grenadier: load("props/mook_grenadier.rgba", images),
            mook_bazooka: load("props/mook_bazooka.rgba", images),
            mook_bazooka_gun: load("props/mook_bazooka_gun.rgba", images),
            mook_jetpack: load("props/mook_jetpack.rgba", images),
            enemy_rocket: load("props/enemy_rocket.rgba", images),
            mook_tank_chassis: load("props/mook_tank_chassis.rgba", images),
            mook_tank_turrets: ["rocket", "launcher"]
                .map(|kind| load(&format!("props/mook_tank_{kind}_turret.rgba"), images)),
            zipline_point: load("props/zipline_point.rgba", images),
            mook_truck: load("props/mook_truck.rgba", images),
            mook_kopter: load("props/mook_kopter_chassis.rgba", images),
            land_mine: load("props/land_mine.rgba", images),
            mine_sign: load("props/mine_sign.rgba", images),
            spikes: load("props/spikes.rgba", images),
            spikes_front: load("props/spikes_front.rgba", images),
            hell_spikes: load("props/hell_spikes.rgba", images),
            hell_spikes_front: load("props/hell_spikes_front.rgba", images),
            doors: ["jungle", "desert", "urban"]
                .map(|theme| load(&format!("props/door_{theme}.rgba"), images)),
            mook_parachute: load("props/mook_parachute.rgba", images),
            propane_barrel: load("props/propane_barrel.rgba", images),
            bullet: load("bros/rambro_bullet.rgba", images),
            saveme_sheet: load("env/l1/cage_saveme_sheet.rgba", images),
            hobro_sheet: load("props/hobro_sheet.rgba", images),
        }
    }
}

#[derive(Component)]
pub struct Cage {
    pub broken: bool,
    pub bubble: Option<Entity>,
    pub hobro: Option<Entity>,
    /// It has stood on something: a cage that hangs in the air from the start
    /// of the level does not fall.
    pub rested: bool,
    pub falling: bool,
    pub vel_y: f32,
}

/// `RescueBro` state machine for the Hobro inside a cage:
/// 0 idle/awaiting proximity, 1 breaking ropes (21+frame clamp 0..9, 0.0667),
/// 2 awaiting hero spawn (30+frame%2, 0.0333), then rescued.
#[derive(Component)]
pub struct Rescue {
    pub freed: bool,
    pub vel_y: f32,
    pub state: u8,
    pub frame: i32,
    pub frame_counter: f32,
    pub timer: f32,
    pub done: bool,
}

/// `RescueBro.Update` SaveMe reaction bubble: `saveMeTimer += t * 0.33`;
/// every 1.5 it calls `RestartBubble(0.6)` (23-frame pop animation).
#[derive(Component)]
pub struct SaveMeBubble {
    pub timer: f32,
    pub anim: f32,
}

#[derive(Component)]
pub struct Checkpoint {
    pub cell: Vec2,
    pub is_final: bool,
    /// `SuperCheckpoint`.
    pub is_super: bool,
    /// `airDropExtraHeight` of an unseen checkpoint (`airDropCheckPoint`).
    pub drop: Option<f32>,
    pub activated: bool,
    pub rise: f32,
    pub anim_time: f32,
    pub flag: Entity,
}

#[derive(Component)]
pub struct CheckpointFlag;

#[derive(Component)]
pub struct PureEvil {
    pub health: i32,
    pub alive: bool,
    pub vel_y: f32,
    pub anim_counter: f32,
}

#[derive(Component, Clone)]
#[require(Idle)]
pub struct Mook {
    pub vel: Vec2,
    pub facing: f32,
    pub grounded: bool,
    pub frame: i32,
    pub frame_counter: f32,
    /// Column of the shooting row of the gun sheet, counts down to 0 (`gunFrame`).
    pub gun_frame: i32,
    pub fire_timer: f32,
    /// Time since the last step of `gun_frame` (`gunCounter`).
    pub fire_anim: f32,
    pub alive: bool,
    pub gun: Entity,
    pub stun: f32,
}

#[derive(Component)]
pub struct MookGun;

#[derive(Component)]
pub struct MookParachute {
    pub owner: Entity,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MookKind {
    #[default]
    Regular,
    /// `MookSuicide` (`variation = 1`): sprints toward the hero flashing
    /// red/white and detonates in a 40 px suicide blast (`MookSuicide.range = 40f`).
    Suicide,
    /// `MookRiotShield` (`variation = 2`): 3 HP trooper with frontal riot shield
    /// blocking bullets until `shieldDamage > 35`, melee, explosion, or flank.
    RiotShield,
    /// `MookBigGuy` (`variation = 3`): 25 HP heavy minigun bruiser (`36x32` sheet,
    /// `0.07 s` rapid `400 px/s` minigun streams, heavy knockback resistance).
    BigGuy,
    /// `ScoutMook` (`variation = 4`): 3 HP, does not shoot but raises the alarm
    /// ([`crate::scout`]).
    Scout,
    /// `MookDog` (`variation = 5`): 1 HP fast attack dog (`DogAI` leaping
    /// bite lunge). He eats corpses ([`crate::dogs`]).
    Dog,
    /// `MookDog.TransformIntoMegaDog`: a [`Self::Dog`] after his meal, 15 HP.
    MegaDog,
    /// `MookGrenadier` (`variation = 7`): 15 HP grenade-lobbing trooper that also
    /// drops a live grenade on death (`MookGrenadier.DropDeathGrenade`).
    Grenadier,
    /// `MookBazooka` (`variation = 8`): 4 HP RPG trooper firing `EnemyRocket`s.
    Bazooka,
    /// `MookJetpack` (`variation = 9`): 3 HP hovering jetpack trooper that
    /// explodes on death.
    Jetpack,
    /// `ZMookSkinless` (`variation = 12` in Hell): 3 HP ferocious skinless Hell trooper.
    Skinless,
    /// `UndeadTrooper` (`DoodadType::HellEnemy`, `variation = 1`, dead from the
    /// start with `2`): 3 HP trooper who rises again ([`crate::undead`]).
    Undead,
    /// `HellDog` (`DoodadType::HellEnemy`, `variation = 0`): 3 HP dog that eats
    /// corpses and gives birth ([`crate::dogs`]).
    HellDog,
    /// `MookSuicideUndead` (`DoodadType::HellEnemy`, `variation = 5`): 3 HP
    /// bomber who leaps at the hero ([`crate::undead_bomber`]).
    UndeadBomber,
    /// `Warlock` (`DoodadType::HellEnemy`, `variation = 3`): 3 HP, summons
    /// undead bombers ([`crate::warlock`]).
    Warlock,
    /// `MookHellBoomer` (`DoodadType::HellEnemy`, `variation = 4`): 25 HP,
    /// vomits acid and bursts into bombers (`36×36`, [`crate::boomer`]).
    HellBoomer,
    /// `MookHellSoulCatcher` (`DoodadType::HellEnemy`, `variation = 10`): 25 HP,
    /// bursts into lost souls as soon as he sees the hero ([`crate::boomer`]).
    SoulCatcher,
    /// `MookHellBigGuy` (`DoodadType::HellEnemy`, `variation = 6`): 40 HP, sends
    /// out walls of flame ([`crate::hell_brute`]).
    HellBigGuy,
    /// `HellLostSoul` (`DoodadType::HellEnemy`, `variation = 8` and `9`): 3 HP,
    /// a burning skull that dives at the hero ([`crate::lost_soul`]).
    LostSoul,
    /// `ZAlienFaceHugger` (`DoodadType::Alien`, `variation = 0`): 1 HP leaping facehugger.
    AlienFaceHugger,
    /// `ZAlienXenomorph` (`DoodadType::Alien`, `variation = 1`): 5 HP fast stalker (`48×48`).
    AlienXenomorph,
    /// `ZAlienBrute` (`DoodadType::Alien`, `variation = 2`): heavy armored Alien Brute (`64×64`).
    AlienBrute,
    /// `ZAlienMelter` (`DoodadType::Alien`, `variation = 3`): rolls at the hero
    /// and bursts into acid ([`crate::melter`]).
    AlienMelter,
    /// `ZAlienMosquito` (`DoodadType::Alien`, `variation = 4`): 3 HP hovering alien mosquito.
    AlienMosquito,
    /// The body of a `Villager` ([`crate::villagers`]).
    Villager(crate::villagers::Look),
}

impl MookKind {
    pub fn is_alien(self) -> bool {
        matches!(
            self,
            Self::AlienFaceHugger
                | Self::AlienXenomorph
                | Self::AlienBrute
                | Self::AlienMelter
                | Self::AlienMosquito
        )
    }

    pub fn is_melee_charger(self) -> bool {
        matches!(
            self,
            Self::Dog
                | Self::MegaDog
                | Self::HellDog
                | Self::AlienFaceHugger
                | Self::AlienXenomorph
                | Self::AlienBrute
        )
    }

    /// `MookDog` and `HellDog`.
    pub fn is_dog(self) -> bool {
        matches!(self, Self::Dog | Self::MegaDog | Self::HellDog)
    }

    pub fn is_bomber(self) -> bool {
        matches!(self, Self::Suicide | Self::UndeadBomber)
    }

    /// `Unit.IsHeavy`.
    pub fn is_heavy(self) -> bool {
        self.is_big_guy() || self.is_boomer()
    }

    /// `MookBigGuy` and its subclass.
    pub fn is_big_guy(self) -> bool {
        matches!(self, Self::BigGuy | Self::HellBigGuy)
    }

    /// `MookHellBoomer` and its subclass.
    pub fn is_boomer(self) -> bool {
        matches!(self, Self::HellBoomer | Self::SoulCatcher)
    }

    /// `Unit.CanBeThrown`.
    pub(crate) fn can_be_thrown(self) -> bool {
        !self.is_heavy() && !matches!(self, Self::AlienBrute | Self::AlienXenomorph)
    }

    /// `Mook.canLandOnFace`. The others hop once after a throw and go on.
    fn lands_on_face(self) -> bool {
        !matches!(
            self,
            Self::RiotShield
                | Self::Scout
                | Self::Dog
                | Self::MegaDog
                | Self::HellDog
                | Self::AlienMelter
                | Self::AlienMosquito
                | Self::LostSoul
        )
    }

    pub fn is_hoverer(self) -> bool {
        matches!(self, Self::Jetpack | Self::AlienMosquito)
    }

    /// `MookRiotShield.FireWeapon` and `SkinnedMook.UseFire` are empty.
    fn shoots(self) -> bool {
        !matches!(
            self,
            Self::RiotShield | Self::Skinless | Self::AlienMelter | Self::Scout
        )
    }

    /// Running speed in px/s: calm, alerted, and frightened or burning
    /// (`speed` of the prefab and its changes in `AnimateRunning`).
    pub(crate) fn run_speeds(self) -> (f32, f32, f32) {
        match self {
            Self::Regular
            | Self::RiotShield
            | Self::Grenadier
            | Self::Bazooka
            | Self::Jetpack
            | Self::Undead
            | Self::Warlock => (70.0, 70.0, 70.0),
            Self::BigGuy | Self::HellBigGuy => (40.0, 40.0, 40.0),
            Self::HellBoomer | Self::SoulCatcher => (20.0, 20.0, 20.0),
            Self::LostSoul => (25.0, 25.0, 25.0),
            // [`Led::gait`] tells how fast he is after an alert.
            Self::Scout => (80.0, 80.0, 80.0),
            Self::Suicide | Self::UndeadBomber | Self::Skinless => (90.0, 140.0, 90.0),
            Self::Dog | Self::MegaDog | Self::HellDog => (100.0, 155.0, 70.0),
            Self::AlienFaceHugger => (90.0, 135.0, 63.0),
            Self::AlienXenomorph => (90.0, 120.0, 63.0),
            Self::AlienMelter => (45.0, 150.0, 31.5),
            Self::AlienMosquito => (60.0, 79.8, 60.0),
            // `BruteHunt::pace` adds the charge.
            Self::AlienBrute => (33.0, 33.0, 33.0),
            Self::Villager(_) => (80.0, 80.0, 80.0),
        }
    }

    /// `Mook.FallDamage` and `AlienBrute.Land`.
    fn deadly_fall(self) -> f32 {
        match self {
            Self::AlienBrute => 81.0,
            // `SkinnedMook.FallDamage`: above every `maxFallSpeed`. The other two
            // only wait.
            Self::Skinless | Self::AlienFaceHugger | Self::AlienMelter => f32::INFINITY,
            _ => 56.0,
        }
    }

    /// `MookDog` and the aliens built on it draw their own running frames
    /// without `CreateFootPoofEffect`.
    fn kicks_dust(self) -> bool {
        !matches!(
            self,
            Self::Dog
                | Self::MegaDog
                | Self::HellDog
                | Self::AlienFaceHugger
                | Self::AlienXenomorph
                | Self::AlienBrute
                | Self::AlienMelter
        )
    }

    /// Running cycle: frame time, frame count, sheet row, and frames per dust
    /// puff. Only the shield mook's prefab has `useNewFrames` off
    /// (`TestVanDammeAnim.AnimateRunning`).
    pub(crate) fn run_cycle(self) -> (f32, i32, usize, i32) {
        match self {
            Self::RiotShield => (0.045, 4, 0, 2),
            Self::HellBoomer | Self::SoulCatcher => (0.1, 8, 1, 4),
            _ => (0.025, 8, 1, 4),
        }
    }

    /// Running cycle of a panicking or a burning enemy: frame time, first
    /// column, frame count, and sheet row (`AnimateRunning` of `Mook` and its
    /// subclasses).
    fn panic_cycle(self, burning: bool) -> (f32, i32, i32, usize) {
        match self {
            Self::Dog
            | Self::MegaDog
            | Self::HellDog
            | Self::AlienFaceHugger
            | Self::AlienXenomorph
            | Self::AlienBrute
            | Self::AlienMelter => (0.04, 0, 8, 1),
            _ if self.is_heavy() => (0.044455, 13, 4, 0),
            Self::Scout => (0.044455, 21, 4, 0),
            Self::Skinless if burning => (0.04, 21, 4, 0),
            Self::Suicide if burning => (0.04, 21, 8, 0),
            Self::UndeadBomber if burning => (0.04, 21, 4, 0),
            _ => (0.044455, 21, 8, 0),
        }
    }

    /// Only these prefabs have an enabled gun renderer: it draws the arms with
    /// the weapon. The other enemies have their arms in the body sheet.
    pub(crate) fn has_gun_sprite(self) -> bool {
        matches!(
            self,
            Self::Regular
                | Self::Bazooka
                | Self::Jetpack
                | Self::BigGuy
                | Self::HellBigGuy
                | Self::RiotShield
                | Self::Skinless
                | Self::Undead
        )
    }

    /// Subclasses of `MookTrooper` carry the weapon upright until the alert.
    fn carries_gun_upright(self) -> bool {
        matches!(
            self,
            Self::Regular | Self::Bazooka | Self::Jetpack | Self::Undead
        )
    }

    /// Cell width of the gun sheet and the shift of the sprite towards the
    /// facing side (`SpriteSM` of `gunSprite`).
    fn gun_dims(self) -> (f32, f32) {
        match self {
            Self::BigGuy | Self::HellBigGuy => (36.0, 4.0),
            _ => (32.0, 0.0),
        }
    }

    /// First column and row of the twelve dancing frames
    /// (`dancingFramesSheetPosition`).
    fn dance_cell(self) -> (i32, usize) {
        match self {
            Self::Regular | Self::RiotShield | Self::Jetpack | Self::Skinless => (15, 13),
            Self::Undead => (15, 12),
            Self::UndeadBomber => (15, 11),
            Self::Bazooka => (0, 12),
            Self::Warlock => (0, 13),
            Self::BigGuy | Self::HellBigGuy | Self::AlienXenomorph => (0, 6),
            Self::Scout => (0, 9),
            Self::Grenadier => (20, 11),
            Self::HellBoomer | Self::SoulCatcher => (20, 6),
            Self::LostSoul => (0, 14),
            Self::Suicide | Self::AlienMosquito => (0, 14),
            Self::Dog | Self::HellDog | Self::AlienMelter => (0, 10),
            Self::MegaDog => (0, 7),
            Self::AlienFaceHugger => (10, 6),
            Self::AlienBrute => (0, 7),
            // Only his body is of this kind.
            Self::Villager(_) => (0, 0),
        }
    }

    /// Body cell in the air (`TestVanDammeAnim.AnimateActualJumpingFrames`).
    fn jump_cell(self, vel: Vec2, frame: i32) -> (usize, usize) {
        let rising = vel.y > 20.0;
        match self {
            Self::RiotShield => (if rising { 1 } else { 2 }, 0),
            Self::HellBoomer | Self::SoulCatcher => (12, 0),
            _ if self.is_alien() => ((frame.max(0) % 4) as usize, 2),
            _ => {
                let first = match (vel.x.abs() > 50.0, rising) {
                    (true, true) => 0,
                    (true, false) => 3,
                    (false, true) => 6,
                    (false, false) => 9,
                };
                (first + (frame.max(0) % 3) as usize, 2)
            }
        }
    }

    /// The clips of his own `SoundHolder` in place of the sounds of a mook.
    pub(crate) fn voice(self, sfx: Sfx) -> Sfx {
        match (self, sfx) {
            (Self::Undead | Self::UndeadBomber, Sfx::MookAlert) => Sfx::UndeadAlert,
            (Self::Undead | Self::UndeadBomber, Sfx::MookPanic) => Sfx::UndeadPanic,
            (Self::Undead | Self::UndeadBomber, Sfx::MookDeath) => Sfx::UndeadDeath,
            (Self::Warlock, Sfx::MookPanic) => Sfx::WarlockPanic,
            (Self::Warlock, Sfx::MookDeath) => Sfx::WarlockDeath,
            (Self::HellBoomer | Self::SoulCatcher, Sfx::MookPanic) => Sfx::BoomerPanic,
            (Self::HellBoomer | Self::SoulCatcher, Sfx::MookDeath) => Sfx::BoomerDeath,
            (Self::HellBigGuy, Sfx::MookAlert) => Sfx::HellBruteAlert,
            (Self::HellBigGuy, Sfx::MookPanic) => Sfx::HellBrutePanic,
            (Self::HellBigGuy, Sfx::MookDeath) => Sfx::HellBruteDeath,
            (Self::LostSoul, Sfx::MookAlert) => Sfx::LostSoulAlert,
            (Self::LostSoul, Sfx::MookPanic) => Sfx::LostSoulPanic,
            (Self::LostSoul, Sfx::MookDeath) => Sfx::LostSoulDeath,
            (Self::Dog | Self::MegaDog, Sfx::MookAlert) => Sfx::DogAlert,
            (Self::Dog | Self::MegaDog, Sfx::MookPanic) => Sfx::DogPanic,
            (Self::Dog | Self::MegaDog, Sfx::MookDeath) => Sfx::DogDeath,
            (Self::HellDog, Sfx::MookAlert) => Sfx::HellDogAlert,
            (Self::HellDog, Sfx::MookPanic) => Sfx::HellDogPanic,
            (Self::HellDog, Sfx::MookDeath) => Sfx::HellDogDeath,
            (Self::AlienFaceHugger, Sfx::MookAlert) => Sfx::HuggerAlert,
            (Self::AlienFaceHugger, Sfx::MookPanic) => Sfx::HuggerPanic,
            (Self::AlienFaceHugger, Sfx::MookDeath) => Sfx::HuggerDeath,
            (Self::AlienMelter, Sfx::MookAlert) => Sfx::MelterAlert,
            (Self::AlienMelter, Sfx::MookPanic) => Sfx::MelterPanic,
            (Self::AlienMelter, Sfx::MookDeath) => Sfx::MelterDeath,
            (Self::AlienMelter, Sfx::GibSplat) => Sfx::MelterHit,
            _ => sfx,
        }
    }

    /// `PlayJumpSound` of those who leap at the hero.
    pub(crate) fn leap_cry(self) -> Sfx {
        match self {
            Self::Dog | Self::MegaDog => Sfx::DogLeap,
            Self::HellDog => Sfx::HellDogJump,
            _ => Sfx::MookAlert,
        }
    }

    /// `health` of the enemy prefab.
    pub(crate) fn health(self) -> i32 {
        match self {
            Self::Dog | Self::AlienFaceHugger => 1,
            Self::Bazooka => 4,
            Self::AlienXenomorph => 5,
            Self::Grenadier | Self::MegaDog => 15,
            Self::BigGuy | Self::HellBoomer | Self::SoulCatcher => 25,
            Self::HellBigGuy => 40,
            Self::AlienBrute => 100,
            _ => 3,
        }
    }

    /// `width` and `height` of the enemy prefab.
    pub(crate) fn unit_size(self) -> Vec2 {
        match self {
            Self::BigGuy => Vec2::new(12.0, 12.5),
            Self::Grenadier => Vec2::new(12.0, 11.0),
            Self::HellBigGuy => Vec2::new(8.0, 12.5),
            Self::AlienXenomorph => Vec2::new(8.0, 11.0),
            Self::HellBoomer | Self::SoulCatcher => Vec2::new(8.0, 15.0),
            Self::AlienBrute => Vec2::new(25.0, 16.0),
            _ => Vec2::new(8.0, 6.0),
        }
    }

    /// `halfWidth` of those who keep a greater distance from walls than
    /// [`MOOK_HALF`].
    fn half_width(self) -> Option<f32> {
        match self {
            Self::AlienBrute => Some(BRUTE_HALF_WIDTH),
            Self::MegaDog => Some(10.0),
            _ => None,
        }
    }

    /// Half of the box between the walls. The small aliens have a lower
    /// `headHeight`.
    pub(crate) fn half(self) -> Vec2 {
        match self {
            Self::AlienFaceHugger | Self::AlienMelter => Vec2::new(MOOK_HALF.x, 7.5),
            _ => MOOK_HALF,
        }
    }

    pub fn frame_dims(self) -> (f32, f32, f32) {
        match self {
            Self::BigGuy | Self::HellBigGuy => (36.0, 32.0, SPRITE_OFFSET_Y),
            Self::HellBoomer | Self::SoulCatcher => (boomer::CELL, boomer::CELL, SPRITE_OFFSET_Y),
            Self::LostSoul => (32.0, 32.0, 8.0),
            Self::AlienXenomorph | Self::MegaDog => (48.0, 48.0, 23.0),
            Self::AlienBrute => (64.0, 64.0, 31.0),
            _ => (32.0, 32.0, SPRITE_OFFSET_Y),
        }
    }
}

/// Jet-propelled flying propane tank (`PropaneBlock.Launch`, `flyingTime = 1.25 s`).
#[derive(Component, Debug, Clone)]
pub struct PropaneRocket {
    pub speed: f32,
    pub timer: f32,
    pub smoke_tick: f32,
}

/// `SteelBlock` in the raw terrain.
const STEEL: u8 = 13;

/// `halfWidth` of the `AlienBrute`: he keeps this distance from walls.
const BRUTE_HALF_WIDTH: f32 = 24.0;
const BRUTE_CHARGE_SPEED: f32 = 160.0;
/// `attackRangeX` and `attackRangeY`, measured from 6 px behind him and 16 px
/// above his feet.
const BRUTE_REACH: Vec2 = Vec2::new(190.0, 64.0);

/// What an `AlienBrute` does after the first sight of a hero (`AlienBruteAI`):
/// he walks after the hero, charges straight ahead once the hero is in front of
/// him, skids to a halt, and stands for a while.
#[derive(Default, Debug, Clone)]
pub struct BruteHunt {
    pub on: bool,
    /// Time left of standing still, and the point he turns to after it.
    pub rest: f32,
    look_at: Option<f32>,
    /// Where he walks, and the time he has been held up by a wall.
    goal: Option<f32>,
    held_up: f32,
    /// Time left of the charge and its age.
    charge: f32,
    charge_age: f32,
    skidding: bool,
    skid_dust: f32,
    /// Frames of the rise and of the fall since he left the ground.
    air_frames: [i32; 2],
    /// Frames left of the crouch after a hard landing.
    crouch: i32,
    /// For [`update_brute_charges`]: a shake of the camera (`SortOfFollow.Shake`)
    /// and a landing that breaks the ground.
    shake: f32,
    slam: bool,
}

impl BruteHunt {
    /// `PolymorphicAI.StopAllActions` and a wait.
    fn halt(&mut self, rest: f32) {
        *self = Self {
            on: self.on,
            rest,
            shake: self.shake,
            ..default()
        };
    }

    /// `AlienBrute.RunFiring` after `damageDelay`.
    fn hurts(&self) -> bool {
        self.charge > 0.0 && self.charge_age > 0.3
    }

    /// Chooses what to do and returns the direction to walk or to run in.
    /// `chance` is a random number from 0 to 1.
    fn think(
        &mut self,
        grid: &TerrainGrid,
        mook: &mut Mook,
        feet: Vec2,
        prey: Option<Vec2>,
        chance: f32,
        dt: f32,
    ) -> f32 {
        // `PolymorphicAI.GetInput`: no steps in the air.
        let steps = f32::from(u8::from(mook.grounded));
        // `AlienBruteAI.IsEnemyNearbyInAttackRange`: he needs no line of sight.
        let in_reach = |mook: &Mook| {
            prey.filter(|prey| {
                let ahead = (prey.x - feet.x) * mook.facing + 6.0;
                let above = prey.y - feet.y - 16.0;
                mook.grounded
                    && (0.0..=BRUTE_REACH.x).contains(&ahead)
                    && above.abs() <= BRUTE_REACH.y
            })
        };
        if self.charge > 0.0 {
            self.charge -= dt;
            self.charge_age += dt;
            if in_reach(mook).is_some() {
                self.charge = self.charge.max(0.125);
            }
            if self.charge > 0.0 {
                return mook.facing * steps;
            }
            self.rest = 0.75 + 0.75 * chance;
            if mook.vel.x.abs() > 10.0 {
                self.skidding = true;
                mook.vel.x = 66.0 * mook.facing;
            }
        }
        if self.rest > 0.0 {
            self.rest -= dt;
            if self.rest > 0.0 {
                return 0.0;
            }
            if let Some(x) = self.look_at.take() {
                mook.facing = if x < feet.x { -1.0 } else { 1.0 };
            }
        }
        let Some(prey) = prey else {
            // `PolymorphicAI.TryForgetPlayer`.
            *self = Self::default();
            return 0.0;
        };
        // `PolymorphicAI.IsBlockedForward`.
        let blocked = |dir: f32| {
            let from = feet + Vec2::new(0.0, 6.0);
            wall_ahead(grid, from, dir, BRUTE_HALF_WIDTH + 2.0).is_some()
        };
        if let Some(goal) = self.goal {
            let dir = (goal - feet.x).signum();
            if blocked(dir) {
                self.held_up += dt;
            }
            if (goal - feet.x).abs() >= BRUTE_HALF_WIDTH && self.held_up <= 0.3 {
                mook.facing = dir;
                return dir * steps;
            }
            self.goal = None;
            self.held_up = 0.0;
        }
        // `AlienBruteAI.DoAlertedThink`.
        if let Some(prey) = in_reach(mook) {
            let way = (prey.x - feet.x).abs() + 60.0 * (0.5 + chance);
            self.charge = (way / BRUTE_CHARGE_SPEED).clamp(0.3, 1.5);
            self.charge_age = 0.0;
            self.look_at = Some(prey.x);
            return mook.facing;
        }
        let towards = if blocked(mook.facing) {
            chance - 0.5
        } else {
            prey.x - feet.x
        };
        mook.facing = towards.signum();
        self.goal = Some(((feet.x / TILE).round() + 3.0 * mook.facing) * TILE);
        mook.facing * steps
    }

    /// The speed in the next frame (`AlienBrute.AddSpeedLeft` and `Update`).
    fn pace(&mut self, mook: &Mook, dir: f32, walk: f32, dt: f32) -> f32 {
        if !mook.grounded {
            return mook.vel.x;
        }
        if self.skidding {
            // `skidToHaltDecel`.
            let left = (mook.vel.x.abs() - 100.0 * dt).max(0.0);
            self.skidding = left > 0.0;
            return left * mook.vel.x.signum();
        }
        if dir == 0.0 {
            return ground_friction(mook.vel.x, dt);
        }
        let speed = if self.charge > 0.0 {
            BRUTE_CHARGE_SPEED
        } else if stomps(mook.frame) {
            0.0
        } else {
            walk
        };
        stride(stride(mook.vel.x, dir, speed, dt), dir, speed, dt)
    }

    /// Time per frame and the body cell.
    fn pose(&self, mook: &Mook, walks: bool) -> (f32, (usize, usize)) {
        let frame = mook.frame.max(0);
        let (rate, col, row) = if !mook.grounded {
            // `AlienBrute.AnimateActualJumpingFrames`.
            let [rise, fall] = self.air_frames;
            let col = match fall {
                _ if mook.vel.y > 50.0 => rise.min(5),
                0..3 => 6 + fall,
                _ => 9 + fall % 3,
            };
            (0.0334, col, 2)
        } else if self.skidding {
            (0.0333, 12, 2)
        } else if self.charge > 0.0 {
            (0.0333, frame % 7, 5)
        } else if walks {
            (if stomps(frame) { 0.05 } else { 0.0333 }, frame % 20, 1)
        } else if self.crouch > 0 {
            (0.0667, 18 - self.crouch, 2)
        } else {
            (0.0667, 0, 0)
        };
        (rate, (col as usize, row))
    }
}

/// The frames of the walk in which an `AlienBrute` stands on his forelegs.
fn stomps(frame: i32) -> bool {
    matches!(frame.rem_euclid(20), 0 | 1 | 10 | 11)
}

/// `TestVanDammeAnim.AddSpeedLeft`: he starts and turns at 25 px/s.
fn stride(vel_x: f32, dir: f32, speed: f32, dt: f32) -> f32 {
    let mut vx = (vel_x * dir).max(25.0) + 2.0 * speed * dt;
    if vx < 50.0 {
        vx += 2.6 * speed * dt;
    }
    dir * vx.min(speed)
}

/// `TestVanDammeAnim.RunGroundFriction`.
fn ground_friction(vel_x: f32, dt: f32) -> f32 {
    vel_x * (1.0 - 25.0 * dt).max(0.0)
}

/// The first solid cell of a horizontal ray.
pub(crate) fn wall_ahead(
    grid: &TerrainGrid,
    from: Vec2,
    dir: f32,
    reach: f32,
) -> Option<(i32, i32)> {
    let cell = |v: f32| ((v + TILE * 0.5) / TILE).floor() as i32;
    let (first, row) = (cell(from.x), cell(from.y));
    let last = cell(from.x + dir * reach);
    (0..=(last - first).abs())
        .map(|i| (first + i * dir as i32, row))
        .find(|&(col, row)| grid.is_solid(col, row))
}

/// Extended Mook runtime state for enemy kind, parachute descent, panic,
/// burning, fire spread (`BurnOthers`), and fall damage.
#[derive(Component, Default, Debug, Clone)]
pub struct MookExtra {
    pub kind: MookKind,
    pub hp: i32,
    pub has_shield: bool,
    pub shield_damage: i32,
    pub big_burst_left: u8,
    pub melee_cooldown: f32,
    pub jetpack_y: f32,
    pub jetpack_vfx: f32,
    pub parachute: Option<Entity>,
    pub flash_timer: f32,
    pub suicide_armed: bool,
    /// A bomber who knows where the hero is without seeing him.
    pub roused: bool,
    pub suicide_timer: f32,
    pub panic: f32,
    pub panic_dir: f32,
    pub burning: f32,
    pub burn_vfx: f32,
    pub was_grounded: bool,
    pub fall_start_y: f32,
    pub attracted: bool,
    /// The place where a corpse waits for a [`CorpseEater`]. He sees nothing else.
    pub lure: Option<Vec2>,
    pub dance: f32,
    /// The hero was in the line of fire, or in the sight of a dog, in
    /// the last frame.
    pub aiming: bool,
    /// Frames since the alert in which a trooper brings the weapon down:
    /// 0 upright, 1 to 6 on the way, 7 level (`MookTrooper.gunAlertFrames`).
    pub gun_lowering: i32,
    pub guard: Option<Guard>,
    /// A scout has thrown his binoculars away.
    pub disarmed: bool,
    /// Only for an `AlienBrute`.
    pub brute: BruteHunt,
    /// How long he runs on without his head (`decapitationCounter`).
    pub headless: Option<f32>,
    pub acid: Option<Acid>,
    /// `xIBlast`: the wind of the exit portal takes him along.
    pub blast_x: f32,
}

impl MookExtra {
    /// `BackSomersault`: not of a facehugger and of a melter who rolls already.
    fn tumbles(&self) -> bool {
        self.kind.can_be_thrown()
            && self.kind != MookKind::AlienFaceHugger
            && !(self.kind == MookKind::AlienMelter && self.suicide_armed)
    }
}

/// Physics corpse launched away from fatal bullets/explosions; bounces off
/// terrain, sprays blood droplets while airborne, and settles on the ground.
#[derive(Component, Debug, Clone)]
pub struct MookCorpse {
    pub kind: MookKind,
    pub headless: bool,
    /// What is left of his health: 0 or less.
    pub hp: i32,
    pub vel: Vec2,
    /// The last force that has struck him.
    pub blow: Vec2,
    pub life: f32,
    pub grounded: bool,
    /// Time since he was thrown or lay down.
    pub time: f32,
}

impl MookCorpse {
    pub fn feet(&self, tf: &Transform) -> Vec2 {
        feet_of(tf, self.kind.frame_dims().2)
    }

    /// `AnimateFallingDeath` and `AnimateActualDeath`.
    pub fn cell(&self, lies: bool) -> Rect {
        let frame = |time: f32| (self.time / time) as usize;
        let (col, row) = match (self.kind, lies) {
            (MookKind::AlienBrute, false) => (frame(0.033).min(4), 6),
            (MookKind::AlienBrute, true) => ((2 + frame(0.045)).min(8), 0),
            (MookKind::AlienMelter, false) => (20 + frame(melter::FRAME_TIME) % 12, 2),
            (MookKind::AlienMelter, true) => (5 + frame(0.045) % 3, 0),
            (MookKind::AlienMosquito | MookKind::LostSoul, false) => (4 + frame(0.0334) % 3, 0),
            (MookKind::AlienMosquito | MookKind::LostSoul, true) => (4 + frame(0.0334) % 4, 0),
            _ => (4 + usize::from(lies), 0),
        };
        let (w, h, _) = self.kind.frame_dims();
        let corner = Vec2::new(col as f32 * w, row as f32 * h);
        Rect::from_corners(corner, corner + Vec2::new(w, h))
    }
}

/// Authentic `Satan` (`PureEvil`) + `SatanAI` state (`Satan.cs` + `SatanAI.cs`):
/// - Unarmed comic villain (`UseFire() {}` is empty); `SatanAI.GetInput`
///   intercepts `Fire` into `special1 = true` (maniacal laughing frames 17..20).
/// - Panics and flees when hit/knocked back (`BackSomersault`).
/// - Blocks the final checkpoint within `96 px` while alive (`CheckPoint.IsBlockedByUnit`).
/// - On bullet death, plays the 22-frame dramatic disintegration (`AnimateDeath`,
///   cols 25..45) shooting dark `EvilParticle` wisps (`ShootOffEvilSpunk`);
///   on explosion/overkill, gibs with blood + 8 `EvilSpunk` wisps (`Satan.Gib`).
#[derive(Component, Debug, Clone)]
pub struct SatanAi {
    pub home_x: f32,
    pub vel_x: f32,
    pub facing: f32,
    pub flee_dir: f32,
    pub using_special: bool,
    pub laugh_frame: i32,
    pub laugh_count: i32,
    pub panic_timer: f32,
    pub patrol_timer: f32,
    pub fade_in_frames: i32,
    pub fade_counter: f32,
    pub dead_frames: i32,
    pub death_frame: i32,
    pub death_counter: f32,
    pub evil_spunk_count: u8,
    pub invuln: f32,
    pub run_frame: i32,
    pub run_counter: f32,
}

impl SatanAi {
    pub fn new(home_x: f32) -> Self {
        Self {
            home_x,
            vel_x: 0.0,
            facing: -1.0,
            flee_dir: 1.0,
            using_special: false,
            laugh_frame: 0,
            laugh_count: 0,
            panic_timer: 0.0,
            patrol_timer: 1.2,
            fade_in_frames: 0,
            fade_counter: 0.0,
            dead_frames: 0,
            death_frame: 0,
            death_counter: 0.0,
            evil_spunk_count: 0,
            invuln: 0.0,
            run_frame: 0,
            run_counter: 0.0,
        }
    }
}

#[derive(SystemParam)]
pub struct EnemyClock<'w> {
    pub cutscene: Option<Res<'w, CutsceneState>>,
    pub fail: Option<Res<'w, crate::flow::MissionFail>>,
    pub extraction: Option<Res<'w, ExtractionState>>,
    pub time_slow: Option<Res<'w, crate::player::TimeSlow>>,
    pub buffs: Option<Res<'w, crate::player::ActiveSpecialBuffs>>,
    pub hitstop: Option<Res<'w, crate::vfx::HitStop>>,
    pub settings: Option<Res<'w, crate::save::GameSettings>>,
}

/// The hero as the enemies of Hell look for him.
#[derive(SystemParam)]
#[allow(clippy::type_complexity)]
pub struct HeroPlace<'w, 's> {
    hero: Query<
        'w,
        's,
        (
            &'static Transform,
            Option<&'static PlayerIntro>,
            Option<&'static PlayerLife>,
        ),
        With<Player>,
    >,
}

impl HeroPlace<'_, '_> {
    /// `None` while he is dead or not in the level yet.
    pub fn feet(&self) -> Option<Vec2> {
        let (tf, intro, life) = self.hero.single().ok()?;
        let away = intro.is_some_and(|i| i.pending) || life.is_some_and(|life| life.dead);
        (!away).then(|| feet_of(tf, SPRITE_OFFSET_Y))
    }
}

impl EnemyClock<'_> {
    /// Time since the last frame, slower for the enemies of Time Bro.
    pub(crate) fn step(&self, time: &Time) -> f32 {
        let slow = self.time_slow.as_deref().is_some_and(|ts| ts.timer > 0.0);
        time.delta_secs().clamp(0.0, 0.0334) * if slow { 0.25 } else { 1.0 }
    }
}

#[derive(Component)]
pub struct EnemyBullet {
    pub vel: Vec2,
    pub life: f32,
}

pub(crate) fn frame_rect(col: usize, row: usize, size: f32) -> Rect {
    Rect::new(
        col as f32 * size,
        row as f32 * size,
        (col + 1) as f32 * size,
        (row + 1) as f32 * size,
    )
}

pub fn spawn_doodads(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    terrain: &L1TerrainSprites,
    grid: &TerrainGrid,
    level: &LevelData,
) {
    spawn_decor(commands, sprites, grid, &level.doodads);
    perch_gulls(commands, sprites, level.biome_theme(), &level.doodads);
    raise_towers(commands, sprites, level.biome_theme(), &level.doodads);
    // The checkpoint next to Satan (`GetNearestEvilUnit(64)`) calls the helicopter
    // of the finale.
    let is_guarded = |cp: &Doodad| {
        let away = |evil: &Doodad| (evil.x - cp.x).abs() + (evil.y - cp.y).abs();
        let mut evil = level.doodads.iter().filter(|d| d.dtype == 4);
        evil.any(|evil| away(evil) < 4)
    };
    eggs::spawn_eggs(commands, sprites, grid);
    for d in &level.doodads {
        let pos = Vec2::new(d.x as f32 * TILE, d.y as f32 * TILE);
        match d.dtype {
            1 | 2 => spawn_level_cage(commands, sprites, terrain, d, pos),
            3 | TOWER => {
                spawn_checkpoint(commands, terrain, d.dtype == TOWER, pos, is_guarded(d));
            }
            75 => spawn_air_drop(commands, d.variation, pos),
            4 => spawn_pure_evil(commands, sprites, pos, ground_top_at(grid, pos)),
            5 => {
                // Variations 6 & 22 (`MookArmouredGuy` / `mechBrown`) spawn as
                // pilotable `MookMech` entities in `src/bosses/mech.rs`.
                if d.variation == 6 || d.variation == 22 {
                    continue;
                }
                let kind = pick_mook_kind(d, level);
                if kind == MookKind::Skinless && hang_over_pit(commands, sprites, grid, pos) {
                    continue;
                }
                let gy = ground_top_at(grid, pos);
                spawn_mook_entity(commands, sprites, Vec2::new(pos.x, gy), kind, false, false);
            }
            6 => {
                let kind = match d.variation {
                    0 => MookKind::AlienFaceHugger,
                    1 => MookKind::AlienXenomorph,
                    2 => MookKind::AlienBrute,
                    3 => MookKind::AlienMelter,
                    4 => MookKind::AlienMosquito,
                    _ if d.variant_index(2) == 0 => MookKind::AlienFaceHugger,
                    _ => MookKind::AlienXenomorph,
                };
                let feet = Vec2::new(pos.x, ground_top_at(grid, pos));
                let alien = spawn_mook_entity(commands, sprites, feet, kind, false, false);
                if kind == MookKind::AlienFaceHugger {
                    cling(commands, grid, alien, pos - Vec2::new(0.0, TILE * 0.5));
                }
            }
            // `HellEnemy`; the worms (7) wait unseen for the call of Satan.
            74 => {
                // `Mook.Start` looks 32 px down; those who start higher fall.
                let ground = ground_top_at(grid, pos);
                let is_near = ground >= pos.y + 6.0 - 32.0;
                let feet = Vec2::new(pos.x, if is_near { ground } else { pos.y });
                let kind = match d.variation {
                    0 => MookKind::HellDog,
                    1 => MookKind::Undead,
                    2 => {
                        lay_undead(commands, sprites, feet);
                        continue;
                    }
                    3 => MookKind::Warlock,
                    4 => MookKind::HellBoomer,
                    5 => MookKind::UndeadBomber,
                    6 => MookKind::HellBigGuy,
                    8 | 9 => MookKind::LostSoul,
                    10 => MookKind::SoulCatcher,
                    12 => {
                        bury_bone_worm(commands, sprites, Vec2::new(pos.x, ground));
                        continue;
                    }
                    _ => continue,
                };
                let mook = spawn_mook_entity(commands, sprites, feet, kind, false, false);
                if kind == MookKind::LostSoul && chance(feet.x + feet.y) > 0.5 {
                    // `AlienMosquito.Start`.
                    let mut mook = commands.entity(mook);
                    mook.entry::<Mook>()
                        .and_modify(|mut mook| mook.facing = 1.0);
                }
            }
            42 => {
                let feet = Vec2::new(pos.x, ground_top_at(grid, pos));
                place_villager(commands, sprites, d, feet);
            }
            57 if place_captive(commands, sprites, d, pos) => {}
            80 => {
                let theme = level.biome_theme();
                place_decoration(commands, sprites, grid, theme, d.variation, pos);
            }
            29 if is_beehive(level, d) => hang_beehive(commands, sprites, grid, pos),
            29 => crate::corpse_cages::spawn_corpse_cage(commands, sprites, grid, level, d),
            _ => {}
        }
    }
}

/// Exact `Map.PlaceDoodad` (`Map.cs:5312-5343`) Mook variation mapping +
/// deterministic `MapData` probability roll when `variation < 0`.
fn pick_mook_kind(d: &Doodad, level: &LevelData) -> MookKind {
    match d.variation {
        0 => return MookKind::Regular,
        1 => return MookKind::Suicide,
        2 => return MookKind::RiotShield,
        3 => return MookKind::BigGuy,
        4 => return MookKind::Scout,
        5 => return MookKind::Dog,
        7 => return MookKind::Grenadier,
        8 => return MookKind::Bazooka,
        9 => return MookKind::Jetpack,
        12 => return MookKind::Skinless,
        _ => {}
    }
    let roll = (d.variant_index(1000) as f32) / 1000.0;
    if level.meta.suicide_mook_prob > 0.0 && roll < level.meta.suicide_mook_prob {
        MookKind::Suicide
    } else if level.meta.big_mook_prob > 0.0
        && roll < level.meta.suicide_mook_prob + level.meta.big_mook_prob
    {
        MookKind::BigGuy
    } else {
        MookKind::Regular
    }
}

/// `Satan::Start` snaps Y to `CalculateGroundHeight()` so he stands on the
/// surface instead of hovering at the doodad cell centre.
fn ground_top_at(grid: &TerrainGrid, pos: Vec2) -> f32 {
    let tx = ((pos.x + TILE * 0.5) / TILE).floor() as i32;
    let mut ty = ((pos.y + TILE * 0.5) / TILE).floor() as i32;
    while ty >= 0 {
        if grid.is_solid(tx, ty) {
            return ty as f32 * TILE + TILE * 0.5;
        }
        ty -= 1;
    }
    pos.y
}

/// A cage with a captive whose root is at `pos`.
fn spawn_cage(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    terrain: &L1TerrainSprites,
    pos: Vec2,
) -> Option<Entity> {
    let (bars, hobro) = (terrain.cage_broken.as_ref()?, terrain.cage_hobro.as_ref()?);
    // Hobro uses the original 32-column `Hobro_anim` sheet; frame 0
    // equals the extracted composite. He is behind the CageBig bars and
    // before the enemies.
    let hobro_entity = commands
        .spawn((
            Sprite {
                image: sprites.hobro_sheet.clone(),
                rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                custom_size: Some(Vec2::splat(32.0)),
                ..default()
            },
            Transform::from_xyz(
                pos.x + hobro.center.x,
                pos.y + hobro.center.y,
                Z_PLAYER - 0.15,
            ),
            Rescue {
                freed: false,
                vel_y: 0.0,
                state: 0,
                frame: 0,
                frame_counter: 0.0,
                timer: 0.0,
                done: false,
            },
        ))
        .id();
    let bubble = spawn_saveme_bubble(commands, sprites, pos);
    let cage = commands.spawn((
        Sprite {
            image: bars.image.clone(),
            custom_size: Some(bars.size),
            ..default()
        },
        Transform::from_xyz(pos.x + bars.center.x, pos.y + bars.center.y, Z_CAGE),
        Cage {
            broken: false,
            bubble: Some(bubble),
            hobro: Some(hobro_entity),
            rested: false,
            falling: false,
            vel_y: 0.0,
        },
    ));
    Some(cage.id())
}

/// The parachute over a falling cage.
#[derive(Component)]
pub struct CageCanopy;

/// The middle of the canopy and of its collider over the middle of the cage.
const CANOPY: Vec2 = Vec2::new(0.0, 24.0);
const CANOPY_SHELL: Vec2 = Vec2::new(0.0, 28.0);

/// `TriggerManager.CreateScriptedBlock` of a cage: its upper left cell is at
/// `corner`.
pub fn spawn_parachuted_cage(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    terrain: &L1TerrainSprites,
    corner: Vec2,
) {
    let Some(bars) = &terrain.cage_broken else {
        return;
    };
    let pos = corner + Vec2::new(8.0, -8.0) - bars.center;
    let Some(cage) = spawn_cage(commands, sprites, terrain, pos) else {
        return;
    };
    let at = Transform::from_translation(CANOPY.extend(-0.002));
    let canopy = commands.spawn((canopy_sprite(sprites), at, CageCanopy));
    let canopy = canopy.id();
    // It hangs in the air: it falls at once.
    let falls = |mut cage: EntityWorldMut| {
        if let Some(mut cage) = cage.get_mut::<Cage>() {
            cage.rested = true;
        }
    };
    commands.entity(cage).add_child(canopy).queue(falls);
}

/// `Parachute.Damage`: without it the cage falls to pieces on the ground.
pub fn strike_canopies(
    mut blows: Blows,
    canopies: Query<(Entity, &GlobalTransform), With<CageCanopy>>,
) {
    let shells: Vec<Shell> = canopies
        .iter()
        .map(|(_, at)| Shell {
            center: at.translation().truncate() + CANOPY_SHELL - CANOPY,
            half: Vec2::new(16.0, 8.0),
            round: 0.0,
        })
        .collect();
    if shells.is_empty() {
        return;
    }
    let canopies: Vec<Entity> = canopies.iter().map(|(entity, _)| entity).collect();
    for (i, _) in blows.at(&shells) {
        blows.commands.entity(canopies[i]).try_despawn();
    }
}

fn spawn_level_cage(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    terrain: &L1TerrainSprites,
    d: &Doodad,
    pos: Vec2,
) {
    match d.dtype {
        1 => {
            spawn_cage(commands, sprites, terrain, pos);
        }
        _ => {
            // CageEmpty: the original's empty cage prefab (bars only).
            if let Some(bars) = &terrain.cage_broken {
                commands.spawn((
                    Sprite {
                        image: bars.image.clone(),
                        custom_size: Some(bars.size),
                        ..default()
                    },
                    Transform::from_xyz(pos.x + bars.center.x, pos.y + bars.center.y, Z_CAGE),
                    Cage {
                        broken: true,
                        bubble: None,
                        hobro: None,
                        rested: false,
                        falling: false,
                        vel_y: 0.0,
                    },
                ));
            }
        }
    }
}

/// The pole of a tower is one of its parts (`raise_towers`).
fn spawn_checkpoint(
    commands: &mut Commands,
    terrain: &L1TerrainSprites,
    is_super: bool,
    pos: Vec2,
    is_final: bool,
) {
    if let Some(pole) = terrain.flagpole.as_ref().filter(|_| !is_super) {
        commands.spawn((
            Sprite {
                image: pole.image.clone(),
                custom_size: Some(pole.size),
                ..default()
            },
            Transform::from_xyz(pos.x + pole.center.x, pos.y + pole.center.y, layer(8.0)),
        ));
    }
    let flag_sheet = terrain.flag_sheet.as_ref();
    let flag = commands
        .spawn((
            // The sheet has 33 frames of 26x32.
            Sprite {
                image: flag_sheet.map_or_else(default, |sheet| sheet.image.clone()),
                rect: Some(Rect::new(0.0, 0.0, FLAG_FRAME_W, FLAG_FRAME_H)),
                custom_size: Some(Vec2::new(FLAG_FRAME_W, FLAG_FRAME_H)),
                ..default()
            },
            Transform::from_xyz(pos.x, pos.y, layer(9.0)),
            Visibility::Hidden,
            CheckpointFlag,
        ))
        .id();
    commands.spawn((
        Checkpoint {
            cell: pos,
            is_final,
            is_super,
            drop: None,
            activated: false,
            rise: 0.0,
            anim_time: 0.0,
            flag,
        },
        Transform::from_xyz(pos.x, pos.y, Z_DOODAD),
    ));
}

/// `checkPointAirdropHighPrefab` and `checkPointAirdropLowPrefab`: nothing of them is
/// seen (`invisibleCheckPoint`).
fn spawn_air_drop(commands: &mut Commands, variation: i32, pos: Vec2) {
    let checkpoint = Checkpoint {
        cell: pos,
        is_final: false,
        is_super: false,
        drop: Some(if variation == 0 { 128.0 } else { 16.0 }),
        activated: false,
        rise: 0.0,
        anim_time: 0.0,
        flag: Entity::PLACEHOLDER,
    };
    commands.spawn((checkpoint, Transform::from_xyz(pos.x, pos.y, Z_DOODAD)));
}

fn spawn_saveme_bubble(commands: &mut Commands, sprites: &DoodadSprites, pos: Vec2) -> Entity {
    // SaveMe child local position is (1, 20) relative to Hobro's transform
    // (live transform y root -22), so its 32x32 sprite centre is at root (9, -2).
    commands
        .spawn((
            Sprite {
                image: sprites.saveme_sheet.clone(),
                rect: Some(Rect::new(0.0, 0.0, SAVEME_FRAME_W, SAVEME_FRAME_H)),
                custom_size: Some(Vec2::new(SAVEME_FRAME_W, SAVEME_FRAME_H)),
                ..default()
            },
            Transform::from_xyz(pos.x + 9.0, pos.y - 2.0, Z_BUBBLE),
            Visibility::Hidden,
            SaveMeBubble {
                timer: 0.0,
                anim: 0.0,
            },
        ))
        .id()
}

fn spawn_pure_evil(commands: &mut Commands, sprites: &DoodadSprites, pos: Vec2, ground_y: f32) {
    commands.spawn((
        Sprite {
            image: sprites.satan.clone(),
            rect: Some(frame_rect(0, 0, 32.0)),
            custom_size: Some(Vec2::splat(32.0)),
            ..default()
        },
        Transform::from_xyz(pos.x, ground_y + SPRITE_OFFSET_Y, Z_ENEMY),
        PureEvil {
            health: 3, // `BroforceObject.health = 3` (dies easily like original Satan!)
            alive: true,
            vel_y: 0.0,
            anim_counter: 0.0,
        },
        SatanAi::new(pos.x),
    ));
}

/// `rises` is the health left to an undead who may stand up again, `None` after
/// a silent kill. It means nothing for the other enemies.
pub(crate) fn spawn_mook_corpse(
    commands: &mut Commands,
    sprites: Option<&DoodadSprites>,
    pos: Vec2,
    impulse: Vec2,
    facing: f32,
    who: impl Into<Victim>,
    rises: Option<i32>,
) -> Option<Entity> {
    static CORPSE_Z_SEQ: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let sprites = sprites?;
    let who = who.into();
    let Victim { kind, headless, .. } = who;
    if who.in_acid {
        acid::break_bones(commands, sprites, kind, pos, facing, impulse);
        return None;
    }
    let seq = CORPSE_Z_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % 500;
    let rises_again = kind == MookKind::Undead && !headless && rises.is_some();
    // `MookHellBoomer.Knock`.
    let weight = if kind.is_boomer() {
        Vec2::new(0.05, 0.2)
    } else {
        Vec2::ONE
    };
    let body = MookCorpse {
        kind,
        headless,
        hp: rises.unwrap_or(0),
        vel: impulse * weight,
        blow: impulse,
        life: if rises_again {
            f32::INFINITY
        } else {
            CORPSE_LIFE
        },
        grounded: false,
        time: 0.0,
    };
    let rect = body.cell(false);
    let mut corpse = commands.spawn((
        Sprite {
            image: sprites.body(who).clone(),
            rect: Some(rect),
            custom_size: Some(rect.size()),
            flip_x: facing < 0.0,
            ..default()
        },
        Transform::from_xyz(pos.x, pos.y, Z_ENEMY - 0.3 - (seq as f32) * 1e-4),
        body,
    ));
    if rises_again {
        corpse.insert(Undead::default());
    }
    if matches!(kind, MookKind::UndeadBomber | MookKind::AlienMelter) {
        corpse.insert(Fuse::new(kind, rises.unwrap_or(0)));
    }
    if kind == MookKind::LostSoul {
        corpse.insert(DeadSoul::default());
    }
    if kind.is_boomer() {
        corpse.insert((Bursting::new(kind, rises.unwrap_or(0)), boomer::anchor()));
    }
    Some(corpse.id())
}

/// [`spawn_mook_corpse`] of one whom `blow` has killed.
#[allow(clippy::too_many_arguments)]
pub(crate) fn fell_mook(
    commands: &mut Commands,
    sprites: Option<&DoodadSprites>,
    pos: Vec2,
    blow: Vec2,
    facing: f32,
    who: impl Into<Victim>,
    rises: Option<i32>,
) {
    let vel = gore::thrown_by(blow);
    if let Some(body) = spawn_mook_corpse(commands, sprites, pos, vel, facing, who, rises) {
        let mut body = commands.entity(body);
        body.entry::<MookCorpse>()
            .and_modify(move |mut body| body.blow = blow);
    }
}

/// Despawns a `MookCorpse` and spawns a friendly zombie [`crate::player::RevivedAlly`]
/// using the original Mook body/gun sheets (`TestVanDammeAnim.Revive`,
/// `BroniversalSoldier.cs:96-104, 466-532`).
pub fn revive_corpse(
    commands: &mut Commands,
    sprites: Option<&DoodadSprites>,
    corpse: Entity,
    feet: Vec2,
    facing: f32,
    seed: u32,
) -> Entity {
    static ALLY_Z_SEQ: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    commands.entity(corpse).try_despawn();
    let seq = ALLY_Z_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % 500;
    let mut s = if seed == 0 { 0x4E51_7E20 } else { seed };
    let mut next = || -> f32 {
        s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        ((s >> 8) as f32) / ((1u32 << 24) as f32)
    };
    let sign = if next() < 0.5 { -1.0 } else { 1.0 };
    // `TestVanDammeAnim.Awake` (`:1144-1145`): offset ±(14..28), timer_offset 2..21.
    let offset_x = sign * (14.0 + next() * 14.0);
    let timer_offset = 2 + (next() * 19.0) as usize;
    let tint = Color::srgb(0.65, 0.92, 0.72);
    let body_img = sprites.map(|sp| sp.mook_body.clone()).unwrap_or_default();
    let gun_img = sprites.map(|sp| sp.mook_gun.clone()).unwrap_or_default();

    let gun = commands
        .spawn((
            Sprite {
                image: gun_img,
                rect: Some(frame_rect(0, 0, 32.0)),
                custom_size: Some(Vec2::splat(32.0)),
                flip_x: facing < 0.0,
                color: tint,
                ..default()
            },
            Transform::from_xyz(0.0, 0.0, 0.05),
            crate::player::RevivedAllyGun,
        ))
        .id();

    let parent = commands
        .spawn((
            Sprite {
                image: body_img,
                rect: Some(frame_rect(1, 2, 32.0)),
                custom_size: Some(Vec2::splat(32.0)),
                flip_x: facing < 0.0,
                color: tint,
                ..default()
            },
            Transform::from_xyz(
                feet.x,
                feet.y + SPRITE_OFFSET_Y,
                crate::player::Z_PLAYER - 0.4 - (seq as f32) * 1e-4,
            ),
            crate::player::RevivedAlly {
                vel: Vec2::new(0.0, 120.0),
                facing,
                fire_delay: 0.0,
                copy_delay: 0.0,
                offset_x,
                grounded: false,
                life: 1,
                timer_offset,
                gun_entity: Some(gun),
                gun_frame: 0,
                gun_counter: 0.0,
                run_time: 0.0,
                rng: s.max(1),
            },
        ))
        .id();
    commands.entity(parent).add_child(gun);
    parent
}

static MOOK_Z_SEQ: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Spawns a Mook (`Regular`, `Suicide`, `RiotShield`, `BigGuy`, or `Dog`),
/// optionally dropping in under a visible `Parachute` canopy.
pub fn spawn_mook_entity(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    feet: Vec2,
    kind: MookKind,
    parachute: bool,
    alerted: bool,
) -> Entity {
    spawn_mook_with_vel(
        commands,
        sprites,
        feet,
        Vec2::ZERO,
        kind,
        parachute,
        alerted,
    )
}

/// The middle of the canopy over the feet of an enemy or a villager.
pub(crate) const MOOK_CANOPY: f32 = 17.7;

/// The canopy over an enemy.
pub(crate) fn spawn_parachute(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    owner: Entity,
    at: &Transform,
) -> Entity {
    let over = Vec3::new(0.0, MOOK_CANOPY - SPRITE_OFFSET_Y, -0.002);
    let at = Transform::from_translation(at.translation + over);
    let canopy = (canopy_sprite(sprites), at, MookParachute { owner });
    commands.spawn(canopy).id()
}

pub(crate) fn canopy_sprite(sprites: &DoodadSprites) -> Sprite {
    Sprite {
        image: sprites.mook_parachute.clone(),
        rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
        custom_size: Some(Vec2::splat(32.0)),
        ..default()
    }
}

/// Spawns a Mook with an explicit initial velocity (used by `TankMookLauncher`).
pub fn spawn_mook_with_vel(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    feet: Vec2,
    vel: Vec2,
    kind: MookKind,
    parachute: bool,
    alerted: bool,
) -> Entity {
    let gun_sheet = match kind {
        MookKind::RiotShield => &sprites.mook_shield,
        MookKind::BigGuy => &sprites.mook_big_gun,
        MookKind::HellBigGuy => &sprites.hell_brute_gun,
        MookKind::Bazooka => &sprites.mook_bazooka_gun,
        MookKind::Skinless => &sprites.mook_skinless_gun,
        MookKind::Undead => &sprites.mook_undead_gun,
        _ => &sprites.mook_gun,
    };
    let (frame_w, frame_h, offset_y) = kind.frame_dims();
    let seq = MOOK_Z_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % 500;
    let z_body = Z_ENEMY + (seq as f32) * 0.004;
    let body = commands
        .spawn((
            Sprite {
                image: sprites.body(kind).clone(),
                rect: Some(Rect::new(0.0, 0.0, frame_w, frame_h)),
                custom_size: Some(Vec2::new(frame_w, frame_h)),
                ..default()
            },
            Transform::from_xyz(feet.x, feet.y + offset_y, z_body),
        ))
        .id();
    let (gun_w, gun_x) = kind.gun_dims();
    let gun_vis = if kind.has_gun_sprite() {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    let gun_row = if kind.carries_gun_upright() { 2.0 } else { 0.0 };
    let gun = commands
        .spawn((
            Sprite {
                image: gun_sheet.clone(),
                rect: Some(Rect::new(
                    0.0,
                    gun_row * 32.0,
                    gun_w,
                    (gun_row + 1.0) * 32.0,
                )),
                custom_size: Some(Vec2::new(gun_w, 32.0)),
                ..default()
            },
            Transform::from_xyz(feet.x + gun_x, feet.y + offset_y, z_body + 0.002),
            gun_vis,
            MookGun,
        ))
        .id();
    let at = Transform::from_xyz(feet.x, feet.y + offset_y, z_body);
    let para_entity = parachute.then(|| spawn_parachute(commands, sprites, body, &at));
    let mook = Mook {
        vel,
        facing: if vel.x.abs() > 1.0 {
            vel.x.signum()
        } else {
            -1.0
        },
        grounded: !parachute && vel.y.abs() < 1.0,
        frame: 0,
        frame_counter: 0.0,
        gun_frame: 0,
        fire_timer: if alerted { 0.3 } else { 0.6 },
        fire_anim: 0.0,
        alive: true,
        gun,
        stun: 0.0,
    };
    commands.entity(body).insert((
        mook,
        MookExtra {
            kind,
            hp: kind.health(),
            has_shield: kind == MookKind::RiotShield,
            roused: alerted && (kind.is_bomber() || kind == MookKind::AlienMelter),
            jetpack_y: if kind.is_hoverer() {
                feet.y + 48.0
            } else {
                0.0
            },
            parachute: para_entity,
            was_grounded: !parachute && !kind.is_hoverer(),
            fall_start_y: feet.y,
            ..Default::default()
        },
    ));
    if matches!(kind, MookKind::Dog | MookKind::HellDog) {
        commands.entity(body).insert(CorpseEater::default());
    }
    if kind == MookKind::Scout {
        enlist(commands, sprites, body, at.translation);
    }
    if kind == MookKind::HellBigGuy {
        commands.entity(body).insert(Brute::new(kind.health()));
    }
    if kind == MookKind::LostSoul {
        commands
            .entity(body)
            .insert(LostSoul::new(kind.health(), alerted));
    }
    if kind.is_boomer() {
        commands
            .entity(body)
            .insert((Wobble::new(kind.health()), boomer::anchor()));
    }
    body
}

pub(crate) fn feet_of(transform: &Transform, offset_y: f32) -> Vec2 {
    transform.translation.truncate() - Vec2::new(0.0, offset_y)
}

/// `Map.CheckCheckPoint`: whoever runs to a checkpoint must come closer.
fn is_at_checkpoint(cell: Vec2, feet: Vec2, speed: f32) -> bool {
    let away = cell - feet;
    let is_coming = speed.abs() > 30.0 && speed.signum() == away.x.signum();
    away.x.abs() <= if is_coming { 10.0 } else { 48.0 } && (away.y + 20.0).abs() <= 40.0
}

/// `CheckPoint` and `SuperCheckpoint`.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_checkpoints(
    mut commands: Commands,
    time: Res<Time>,
    grid: Option<Res<TerrainGrid>>,
    cutscene: Option<Res<CutsceneState>>,
    fail: Option<Res<crate::flow::MissionFail>>,
    mut extraction: Option<ResMut<ExtractionState>>,
    mut restart: Option<ResMut<RestartPoint>>,
    mut lives: Option<ResMut<PlayerLives>>,
    mut brotality: Option<ResMut<Brotality>>,
    stats: Option<Res<crate::menu::MissionStats>>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut player_q: Query<
        (
            &mut Player,
            &Transform,
            Option<&PlayerIntro>,
            Option<&PlayerLife>,
            &mut Parachute,
        ),
        (With<Player>, Without<Checkpoint>),
    >,
    mut checkpoint_q: Query<&mut Checkpoint, Without<Player>>,
    evils: Query<(&PureEvil, &Transform)>,
) {
    if cutscene.is_some_and(|c| c.active) || fail.is_some_and(|f| f.active) {
        return;
    }
    let Ok((mut player, player_tf, intro, life, mut chute)) = player_q.single_mut() else {
        return;
    };
    // `CheckForCheckPoints`: a body reaches a checkpoint as well. It has paid with its
    // life before.
    let is_there =
        !intro.is_some_and(|i| i.pending) && life.is_none_or(|life| !life.dead || life.hit_applied);
    let feet = feet_of(player_tf, SPRITE_OFFSET_Y);
    let ground = grid
        .as_deref()
        .and_then(|grid| ground_below(grid, feet, 196.0))
        .filter(|ground| feet.y > ground + 48.0);
    let shadow = ground.map(|ground| Vec2::new(feet.x, ground + 32.0));
    let dt = time.delta_secs().clamp(0.0, 0.05);
    let world_size = grid
        .as_deref()
        .map(TerrainGrid::world_size)
        .unwrap_or(Vec2::new(76.0 * TILE, 38.0 * TILE));
    for mut cp in &mut checkpoint_q {
        if cp.activated {
            cp.rise = (cp.rise + FLAG_RAISE_SPEED * dt).min(FLAG_RAISE);
            cp.anim_time += dt;
        }
        // `CheckPoint.IsBlockedByUnit`: by the Satan next to it.
        let is_held = cp.is_final
            && evils
                .iter()
                .any(|(e, tf)| e.alive && tf.translation.truncate().distance(cp.cell) < 96.0);
        let is_near = |at: Vec2| is_at_checkpoint(cp.cell, at, player.vel.x);
        if !is_there || is_held || !(is_near(feet) || shadow.is_some_and(is_near)) {
            continue;
        }
        // `SetCheckPoint` and `GetCheckPointOffset`, for one that he has reached before
        // as well.
        player.spawn = cp.cell + Vec2::new(8.0, 16.0);
        chute.drop = cp.drop;
        if std::mem::replace(&mut cp.activated, true) {
            continue;
        }
        if let Some(brotality) = brotality.as_deref_mut() {
            let stats = stats.as_deref().copied().unwrap_or_default();
            brotality.reach_checkpoint(cp.is_super, stats);
        }
        if cp.is_super {
            if let Some(lives) = lives.as_deref_mut() {
                lives.0 = lives.0.max(1);
            }
            if let Some(restart) = restart.as_deref_mut() {
                restart.0 = Some(((cp.cell.x / TILE) as i32, (cp.cell.y / TILE) as i32));
            }
        }
        let sound = if cp.is_super {
            Sfx::SuperCheckpoint
        } else {
            Sfx::Checkpoint
        };
        emit_sfx(&mut sfx, sound);
        if cp.drop.is_none() {
            emit_sfx(&mut sfx, Sfx::Cheer);
        }
        if cp.is_final && grid.as_deref().is_some_and(|grid| grid.is_hell) {
            spawn_exit_portal(&mut commands, cp.cell);
        } else if cp.is_final
            && let Some(ext) = extraction.as_deref_mut()
        {
            ext.call(cp.cell, world_size);
        }
    }
}

pub fn update_checkpoint_flags(
    checkpoint_q: Query<&Checkpoint>,
    mut flag_q: Query<
        (&mut Transform, &mut Sprite, &mut Visibility),
        (With<CheckpointFlag>, Without<Checkpoint>),
    >,
) {
    for cp in &checkpoint_q {
        let Ok((mut tf, mut sprite, mut vis)) = flag_q.get_mut(cp.flag) else {
            continue;
        };
        if !cp.activated {
            *vis = Visibility::Hidden;
            continue;
        }
        *vis = Visibility::Inherited;
        let [x, top] = if cp.is_super { TOWER_FLAG } else { FLAG_AT };
        tf.translation.x = cp.cell.x + x;
        tf.translation.y = cp.cell.y + top - FLAG_RAISE + cp.rise;
        let frame = ((cp.anim_time / FLAG_FRAME_TIME) as usize) % FLAG_FRAMES;
        sprite.rect = Some(Rect::new(
            frame as f32 * FLAG_FRAME_W,
            0.0,
            (frame + 1) as f32 * FLAG_FRAME_W,
            FLAG_FRAME_H,
        ));
    }
}

pub fn update_saveme_bubbles(
    time: Res<Time>,
    cutscene: Option<Res<CutsceneState>>,
    fail: Option<Res<crate::flow::MissionFail>>,
    mut bubbles: Query<(&mut SaveMeBubble, &mut Sprite, &mut Visibility)>,
) {
    if cutscene.is_some_and(|c| c.active) || fail.is_some_and(|f| f.active) {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.05);
    for (mut bubble, mut sprite, mut vis) in &mut bubbles {
        bubble.timer += dt * 0.33;
        if bubble.timer > SAVEME_INTERVAL && bubble.anim <= 0.0 {
            bubble.timer -= SAVEME_INTERVAL;
            bubble.anim = SAVEME_POP_TIME;
        }
        if bubble.anim > 0.0 {
            bubble.anim -= dt;
            *vis = Visibility::Inherited;
            let elapsed = (SAVEME_POP_TIME - bubble.anim).max(0.0);
            let frame = ((elapsed / SAVEME_POP_TIME * SAVEME_FRAMES as f32) as usize)
                .min(SAVEME_FRAMES - 1);
            sprite.rect = Some(Rect::new(
                frame as f32 * SAVEME_FRAME_W,
                0.0,
                (frame + 1) as f32 * SAVEME_FRAME_W,
                SAVEME_FRAME_H,
            ));
            if bubble.anim <= 0.0 {
                *vis = Visibility::Hidden;
            }
        } else {
            *vis = Visibility::Hidden;
        }
    }
}

fn rect_contains(center: Vec2, half: Vec2, point: Vec2) -> bool {
    (point.x - center.x).abs() <= half.x && (point.y - center.y).abs() <= half.y
}

fn break_cage(
    commands: &mut Commands,
    cage: &mut Cage,
    vis: &mut Visibility,
    rescues: &mut Query<&mut Rescue>,
) {
    cage.broken = true;
    *vis = Visibility::Hidden; // Block.SetCollapsedVisuals disables CageBig
    if let Some(bubble) = cage.bubble.take() {
        commands.entity(bubble).try_despawn();
    }
    if let Some(hobro) = cage.hobro
        && let Ok(mut r) = rescues.get_mut(hobro)
    {
        r.freed = true;
    }
}

/// Samples along `start..=end` (clipped by solid terrain when `affect_scenery`)
/// so fast bullets never tunnel through enemies/cages and never hit through walls.
fn bullet_sweep_samples(
    grid: Option<&TerrainGrid>,
    start: Vec2,
    end: Vec2,
    half: Vec2,
    affect_scenery: bool,
) -> Vec<Vec2> {
    let diff = end - start;
    let steps = ((diff.length() / 4.0).ceil() as usize).max(1);
    let mut out = Vec::with_capacity(steps + 1);
    out.push(start);
    if diff.length_squared() <= 1e-6 {
        return out;
    }
    for i in 1..=steps {
        let p = start + diff * (i as f32 / steps as f32);
        if affect_scenery
            && let Some(g) = grid
            && collides_solid_centered(g, p, half)
        {
            break;
        }
        out.push(p);
    }
    out
}

/// How far a bullet reaches from its middle (`HitUnits` of the projectiles).
fn bullet_reach(def: &crate::assets::bro_defs::ProjectileDef) -> Vec2 {
    let size = def.size;
    match def.class {
        "BrocheteMachete" | "BroxmasSpecialKnife" | "PredabroSpear" | "ThrowingKnife" => {
            Vec2::splat(5.0)
        }
        "BulletGuidedRobrocop"
        | "BulletPredabroShoulderCannon"
        | "BulletShockWave"
        | "BulletSnakeBroskin"
        | "FlameBullet" => Vec2::splat(8.0),
        "Boomerang" => Vec2::new(size, size * 1.3),
        "Chakram" | "FlameShotgunProjectile" | "RemoteRocket" => Vec2::splat(size),
        _ => Vec2::new(size, size * 0.5),
    }
}

/// Per-bullet hit list attached to `BulletShockWave` shots so each penetration
/// hits a given Mook at most once across frames without a `0.1 s` cooldown.
#[derive(Component, Default)]
pub struct ShockWaveHitList(Vec<Entity>);

/// `MookGrenadier.DropDeathGrenade`.
pub(crate) fn drop_grenade(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    feet: Vec2,
    vel_x: f32,
) {
    commands.spawn((
        crate::enemies::EnemyBomb {
            vel: Vec2::new(vel_x * 0.25, 130.0),
            life: 1.4,
        },
        Sprite {
            image: sprites.bullet.clone(),
            rect: Some(Rect::new(0.0, 0.0, 16.0, 16.0)),
            custom_size: Some(Vec2::splat(12.0)),
            color: Color::srgb(0.45, 0.85, 0.25),
            ..default()
        },
        Transform::from_xyz(feet.x, feet.y + SPRITE_OFFSET_Y + 4.0, Z_ENEMY_BULLET),
    ));
}

/// Bullet and player-contact handling for cages, mooks and PureEvil.
#[allow(clippy::too_many_arguments)]
pub fn resolve_doodad_hits(
    mut commands: Commands,
    time: Option<Res<Time>>,
    grid: Option<Res<TerrainGrid>>,
    sprites: Option<Res<DoodadSprites>>,
    clock: EnemyClock,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mut booms: MessageWriter<crate::player::Explosion>,
    mut bullets: Query<
        (
            Entity,
            &mut Transform,
            &mut crate::player::Bullet,
            Option<&mut crate::player::SachelPackSticky>,
            Option<&crate::player::StrikeBox>,
            Option<&mut crate::player::ShockWaveState>,
            Option<&mut ShockWaveHitList>,
            Option<&mut crate::player::DragonPellet>,
            Option<&mut crate::player::PredabroSpearState>,
        ),
        (
            Without<Player>,
            Without<Cage>,
            Without<Mook>,
            Without<PureEvil>,
            Without<MookCorpse>,
        ),
    >,
    player_q: Query<(&Transform, Option<&PlayerIntro>, Option<&PlayerLife>), With<Player>>,
    mut cages: Query<
        (Entity, &mut Cage, &Transform, &mut Visibility),
        (With<Cage>, Without<Player>, Without<Rescue>),
    >,
    mut rescues: Query<&mut Rescue>,
    (mut mooks, mut bodies, thrown): (
        Query<
            (Entity, &mut Mook, &Transform, Option<&mut MookExtra>),
            (With<Mook>, Without<Player>),
        >,
        Query<(
            Entity,
            &mut MookCorpse,
            &Transform,
            Option<&mut Undead>,
            Option<&mut Bursting>,
            Has<Strung>,
        )>,
        Query<
            (Entity, &Transform, Has<MookCorpse>),
            (
                Or<(With<OnBack>, With<MookCorpse>)>,
                Without<crate::player::Bullet>,
            ),
        >,
    ),
    mut evils: Query<
        (Entity, &mut PureEvil, &Transform, Option<&mut SatanAi>),
        (With<PureEvil>, Without<Player>),
    >,
    mut strikes: Option<ResMut<crate::player::StrikeHits>>,
    mut credit: Credit,
) {
    if clock.cutscene.is_some_and(|c| c.active) || clock.fail.is_some_and(|f| f.active) {
        return;
    }
    if let Some(sh) = strikes.as_deref_mut() {
        sh.hits.clear();
    }
    let dt = time
        .as_deref()
        .map(|t| t.delta_secs().clamp(0.0, 0.0334))
        .unwrap_or(0.0);
    let boarded = clock.extraction.is_some_and(|e| e.is_boarded());
    let player_feet = player_q.single().ok().and_then(|(tf, intro, life)| {
        if boarded || intro.is_some_and(|i| i.pending) || life.is_some_and(|l| l.dead) {
            None
        } else {
            Some(feet_of(tf, SPRITE_OFFSET_Y))
        }
    });
    for (_entity, mut cage, tf, mut vis) in &mut cages {
        if cage.broken {
            continue;
        }
        let center = tf.translation.truncate();
        let touched = player_feet.is_some_and(|p| {
            let body = p + Vec2::new(0.0, 9.5);
            rect_contains(center, CAGE_HALF, body)
        });
        if touched {
            break_cage(&mut commands, &mut cage, &mut vis, &mut rescues);
            emit_sfx(&mut sfx, Sfx::TileBreakWood);
            emit_vfx(&mut vfx, VfxEvent::CageDebris { pos: center });
        }
    }

    for (
        bullet_entity,
        mut bullet_tf,
        mut bullet,
        mut sachel,
        strike_box,
        mut shock_wave,
        mut sw_hits,
        mut dragon_pellet,
        mut predabro_spear,
    ) in &mut bullets
    {
        if let Some(sticky) = sachel.as_deref_mut() {
            // `SachelPack`: either rides on its stuck Mook (`HitWalls` transform
            // follow + detach on death) or tries to stick to a living Mook in
            // flight (`TryStickToUnit` -> `StickToUnit` panic/alert), never
            // instant-killing on contact before its 1.0 s fuse expires.
            if let Some(me) = sticky.stuck_unit {
                let center = bullet_tf.translation.truncate() - sticky.stuck_local_offset;
                // The body of a thrown mook who has just died is a new entity.
                let body = |(_, tf, dead): &(Entity, &Transform, bool)| {
                    *dead && tf.translation.truncate().distance(center) < TILE
                };
                let carrier = thrown
                    .get(me)
                    .ok()
                    .or_else(|| thrown.iter().find(body).filter(|_| !mooks.contains(me)));
                if let Some((unit, tf, _)) = carrier.filter(|_| sticky.stick_to_dead) {
                    sticky.stuck_unit = Some(unit);
                    let at = tf.translation.truncate() + sticky.stuck_local_offset;
                    bullet_tf.translation = at.extend(bullet_tf.translation.z);
                } else if let Ok((_, mook, mtf, _)) = mooks.get(me)
                    && mook.alive
                {
                    let mpos = mtf.translation.truncate();
                    let sign = if mook.facing < 0.0 { -1.0 } else { 1.0 };
                    bullet_tf.translation.x = mpos.x + sticky.stuck_local_offset.x * sign;
                    bullet_tf.translation.y = mpos.y + sticky.stuck_local_offset.y;
                    bullet.vel = mook.vel;
                } else {
                    sticky.stuck_unit = None;
                    sticky.sticky_to_units = false;
                }
                continue;
            }
            if sticky.sticky_to_units {
                let p = bullet_tf.translation.truncate();
                let samples = bullet_sweep_samples(
                    grid.as_deref(),
                    p,
                    p + bullet.vel * dt,
                    Vec2::splat(2.0),
                    true,
                );
                let throw_vx = bullet.vel.x;
                'sachel_scan: for &sp in &samples {
                    for (entity, mook, tf, mut extra) in &mut mooks {
                        if !mook.alive {
                            continue;
                        }
                        let mpos = tf.translation.truncate();
                        if rect_contains(mpos - Vec2::new(0.0, 2.0), Vec2::new(10.0, 12.0), sp) {
                            let sign = if mook.facing < 0.0 { -1.0 } else { 1.0 };
                            sticky.stuck_unit = Some(entity);
                            sticky.stuck_local_offset = Vec2::new(
                                ((sp.x - mpos.x) * sign).clamp(-6.0, 6.0),
                                (sp.y - mpos.y).clamp(-8.0, 10.0),
                            );
                            bullet_tf.translation.x = mpos.x + sticky.stuck_local_offset.x * sign;
                            bullet_tf.translation.y = mpos.y + sticky.stuck_local_offset.y;
                            bullet.vel = Vec2::ZERO;
                            if let Some(ex) = extra.as_deref_mut() {
                                ex.panic = ex.panic.max(bullet.life + 0.25);
                                ex.panic_dir = if throw_vx.abs() > 1.0 {
                                    throw_vx.signum()
                                } else {
                                    mook.facing
                                };
                            }
                            emit_sfx(&mut sfx, Sfx::TileBreakWood);
                            let kind = extra.as_deref().map(|e| e.kind).unwrap_or_default();
                            emit_sfx(&mut sfx, kind.voice(Sfx::MookAlert));
                            emit_vfx(
                                &mut vfx,
                                VfxEvent::AlertBubble {
                                    pos: mpos + Vec2::new(0.0, 14.0),
                                },
                            );
                            break 'sachel_scan;
                        }
                    }
                }
            }
            continue;
        }
        if bullet.hit_cooldown > 0.0 || predabro_spear.as_deref().is_some_and(|s| s.stuck) {
            continue;
        }
        let p = bullet_tf.translation.truncate();
        let def = bullet.def;
        let bhalf = if let Some(sb) = strike_box {
            sb.half
        } else if def.sprite.is_none() {
            // Melee sword swing hitbox (Xebro): full 20x20 arc.
            Vec2::new(10.0, 10.0)
        } else {
            Vec2::new(
                3.0 * (def.size / 8.0) * if def.wide { 1.6 } else { 1.0 },
                2.5 * (def.size / 8.0),
            )
        };
        let samples = bullet_sweep_samples(
            grid.as_deref(),
            p,
            p + bullet.vel * dt,
            bhalf,
            def.affect_scenery,
        );
        let is_blade = strike_box.is_some() || def.sprite.is_none();
        let blow = strike_box.map_or(bullet.vel, |sb| sb.force);
        let reach = bullet_reach(&def);
        // `Map.HitUnits`.
        let is_shot = |feet: Vec2, size: Vec2, at: Vec2| {
            let gap = feet + Vec2::new(0.0, size.y * 0.5 + 4.0) - at;
            (gap.abs() - reach).cmplt(size).all()
        };
        // `Map.HitClosestUnit`: a knife takes one unit, and the living before
        // the dead.
        let is_knife = strike_box.is_some_and(|sb| sb.tag == KNIFE);
        let gap = |feet: Vec2, size: Vec2| knife_gap(grid.as_deref()?, p, feet, size);
        let prey = is_knife.then(|| {
            let closest = |a: &(f32, Entity), b: &(f32, Entity)| a.0.total_cmp(&b.0);
            let living = mooks.iter().filter(|(_, mook, ..)| mook.alive);
            let living = living.filter_map(|(entity, _, tf, extra)| {
                let kind = extra.map(|e| e.kind).unwrap_or_default();
                let feet = feet_of(tf, kind.frame_dims().2);
                Some((gap(feet, kind.unit_size())?, entity))
            });
            let dead = bodies.iter().filter_map(|(entity, corpse, tf, ..)| {
                Some((gap(corpse.feet(tf), corpse.kind.unit_size())?, entity))
            });
            let prey = living.min_by(closest).or_else(|| dead.min_by(closest));
            prey.map(|(_, entity)| entity)
        });
        let is_acid = bullet.def.class == "SlimeDrop";
        let seconds = time.as_deref().map_or(0.0, |t| t.elapsed_secs());
        let mut consumed = false;
        let mut any_hit = false;
        let mut hit_pos = p;
        let mut hit_mooks: Vec<Entity> = Vec::new();
        let mut hit_evils: Vec<Entity> = Vec::new();
        for &sp in &samples {
            if consumed || predabro_spear.as_deref().is_some_and(|s| s.stuck) {
                break;
            }
            for (_entity, mut cage, tf, mut vis) in &mut cages {
                if !consumed
                    && !cage.broken
                    && rect_contains(
                        tf.translation.truncate(),
                        CAGE_HALF + Vec2::splat(4.0) + bhalf,
                        sp,
                    )
                {
                    break_cage(&mut commands, &mut cage, &mut vis, &mut rescues);
                    emit_sfx(&mut sfx, Sfx::TileBreakWood);
                    emit_vfx(
                        &mut vfx,
                        VfxEvent::CageDebris {
                            pos: tf.translation.truncate(),
                        },
                    );
                    any_hit = true;
                    hit_pos = sp;
                    bullet.pierce_left -= 1;
                    if bullet.pierce_left <= 0 {
                        consumed = true;
                    }
                }
            }
            for (entity, mut mook, tf, mut extra) in &mut mooks {
                if consumed
                    || !mook.alive
                    || hit_mooks.contains(&entity)
                    || sw_hits.as_deref().is_some_and(|hl| hl.0.contains(&entity))
                    || dragon_pellet
                        .as_deref()
                        .is_some_and(|dp| dp.hit.contains(&entity))
                {
                    continue;
                }
                // `BrocheteMachete` & `BroxmasSpecialKnife` impale & drag non-heavy Mooks via `update_brochete_machetes`!
                if matches!(def.class, "BrocheteMachete" | "BroxmasSpecialKnife")
                    && !extra.as_deref().is_some_and(|e| e.kind.is_heavy())
                {
                    continue;
                }
                // `Map.DecapitateUnits`.
                if strike_box.is_some_and(|sb| sb.tag == HEADSMAN)
                    && extra.as_deref().is_some_and(|e| e.headless.is_some())
                {
                    continue;
                }
                if strike_box.is_some_and(|sb| sb.tag == HELL_FLAME)
                    && extra
                        .as_deref()
                        .is_some_and(|e| e.kind == MookKind::HellBigGuy)
                {
                    continue;
                }
                let kind = extra.as_deref().map(|e| e.kind).unwrap_or_default();
                let feet = feet_of(tf, kind.frame_dims().2);
                let is_in_reach = if is_blade {
                    let middle = tf.translation.truncate() - Vec2::new(0.0, 2.0);
                    rect_contains(middle, Vec2::new(9.0, 11.0) + bhalf, sp)
                } else {
                    is_shot(feet, kind.unit_size(), sp)
                };
                if prey.map_or(is_in_reach, |prey| prey == Some(entity)) {
                    hit_mooks.push(entity);
                    let pre_hp = extra.as_deref().map(|e| e.hp).unwrap_or(1);
                    let max_hp = kind.health().max(pre_hp);
                    let is_dragon_main =
                        dragon_pellet.is_some() && bullet.def.class == "FlameShotgunProjectile";
                    let is_fire = !is_dragon_main
                        && matches!(bullet.def.class, "FlameBullet" | "FlameShotgunProjectile");
                    // `MookHellBoomer.Damage`.
                    let is_stabbed = pre_hp > 6
                        && extra.as_deref().is_some_and(|e| e.kind.is_boomer())
                        && is_silent(bullet.def.class, strike_box);
                    let unit_dmg = if is_dragon_main {
                        crate::player::bros::toll_broad::MAIN_UNIT_DAMAGE
                    } else {
                        bullet.def.damage.max(1)
                    } + if is_stabbed { 4 } else { 0 };
                    let wound = extra.as_deref().map_or(Wound::Body(unit_dmg), |ex| {
                        let shot = (bullet.def.class, strike_box);
                        wound(ex, shot, unit_dmg, sp.y - feet.y, seconds + sp.x)
                    });
                    let unit_dmg = match wound {
                        Wound::Body(damage) => damage,
                        Wound::Falls | Wound::Runs(_) => pre_hp,
                    };
                    // `MookRiotShield.Damage` (`MookRiotShield.cs:20-38`): frontal
                    // bullets are blocked by the shield (`shieldDamage += dmg`,
                    // metallic spark + tiny knockback) until `shieldDamage > 35`,
                    // melee/knife strike, explosion, or flanking from behind.
                    let hit_dir = if bullet.vel.x.abs() > 1.0 {
                        bullet.vel.x.signum()
                    } else if let Some(sb) = strike_box {
                        if sb.force.x.abs() > 1.0 {
                            sb.force.x.signum()
                        } else {
                            -mook.facing
                        }
                    } else {
                        -mook.facing
                    };
                    let shielded_front = extra.as_deref().is_some_and(|ex| {
                        ex.kind == MookKind::RiotShield
                            && ex.has_shield
                            && ex.panic <= 0.0
                            && hit_dir != mook.facing
                    });
                    if shielded_front && !is_fire {
                        let mpos = tf.translation.truncate();
                        let disarm = if let Some(ex) = extra.as_deref_mut() {
                            ex.shield_damage += unit_dmg;
                            strike_box.is_some() || ex.shield_damage > 35
                        } else {
                            false
                        };
                        if disarm && let Some(ex) = extra.as_deref_mut() {
                            disarm_shield(&mut mook, ex, mpos, &mut sfx, &mut vfx);
                            ex.panic = 1.4;
                            ex.panic_dir = hit_dir;
                            mook.vel.x += hit_dir * 75.0;
                            emit_sfx(&mut sfx, Sfx::MookPanic);
                        } else {
                            mook.vel.x += hit_dir * 12.0;
                            mook.vel.y = mook.vel.y.max(15.0);
                            emit_sfx(&mut sfx, Sfx::TileBreakStone);
                            emit_vfx(
                                &mut vfx,
                                VfxEvent::BarrelSparks {
                                    pos: mpos + Vec2::new(mook.facing * 8.0, 4.0),
                                },
                            );
                        }
                        if let (Some(sb), Some(sh)) = (strike_box, strikes.as_deref_mut()) {
                            sh.hits.push(sb.hit(entity, mpos, max_hp));
                        }
                        any_hit = true;
                        hit_pos = sp;
                        consumed = true;
                        continue;
                    }
                    if is_acid
                        && !kind.is_alien()
                        && let Some(ex) = extra.as_deref_mut()
                    {
                        let enemy = (entity, &mut *mook, ex, tf);
                        let seed = seconds + sp.x;
                        let sprites = sprites.as_deref();
                        acid::cover_enemy(&mut commands, sprites, &mut vfx, enemy, blow, seed);
                    } else if is_fire
                        && let Some(ex) = extra.as_deref_mut()
                        && ex.burning <= 0.0
                        && ex.acid.is_none()
                    {
                        // Fire ignites Mook into panicked burning sprint before death!
                        ex.burning = 1.6;
                        ex.panic = 1.6;
                        ex.panic_dir = if bullet.vel.x != 0.0 {
                            bullet.vel.x.signum()
                        } else {
                            -mook.facing
                        };
                        emit_sfx(&mut sfx, ex.kind.voice(Sfx::MookPanic));
                        emit_vfx(
                            &mut vfx,
                            VfxEvent::FlamePuff {
                                pos: tf.translation.truncate(),
                            },
                        );
                    } else if let Wound::Runs(run) = wound
                        && let Some(ex) = extra.as_deref_mut()
                    {
                        tear_head_off(&mut vfx, &mut sfx, kind, feet, blow);
                        ex.hp = 1;
                        ex.headless = Some(run);
                        ex.suicide_armed = false;
                        ex.panic = 2.5;
                        ex.panic_dir = match kind {
                            MookKind::Skinless | MookKind::Grenadier | MookKind::Suicide => {
                                blow.x.signum()
                            }
                            _ if chance(run) < 0.5 => -1.0,
                            _ => 1.0,
                        };
                        // `Knock`.
                        if is_blade && blow.y >= 100.0 {
                            let weight = if kind.is_big_guy() {
                                Vec2::new(0.05, 0.2)
                            } else {
                                Vec2::ONE
                            };
                            let limit = Vec2::new(200.0, 400.0);
                            mook.vel = (mook.vel + blow * weight).clamp(-limit, limit);
                            mook.grounded = false;
                        }
                        if blow.y > 400.0 && !kind.is_big_guy() {
                            commands.entity(entity).insert(ThrownMook::knocked());
                        }
                        credit.give(bullet_entity);
                        if let (Some(sb), Some(sh)) = (strike_box, strikes.as_deref_mut()) {
                            sh.hits.push(crate::player::StrikeHit {
                                killed: true,
                                ..sb.hit(entity, feet, max_hp)
                            });
                        }
                    } else {
                        let mpos = tf.translation.truncate();
                        let mut survived = false;
                        if let Some(ex) = extra.as_deref_mut() {
                            ex.hp -= unit_dmg;
                            survived = ex.hp > 0;
                            if matches!(wound, Wound::Falls) {
                                tear_head_off(&mut vfx, &mut sfx, kind, feet, blow);
                                ex.headless = Some(0.0);
                            }
                        }
                        let bleeds = extra.as_deref().is_none_or(|ex| ex.acid.is_none());
                        if !bleeds {
                            // Nothing but bones is left of him.
                        } else if is_blade {
                            gore::cut(&mut vfx, kind, feet, unit_dmg, blow);
                        } else if !is_fire {
                            gore::gush(&mut vfx, kind, feet, sp.y, bullet.vel);
                        }
                        let splat = if survived {
                            kind.voice(Sfx::GibSplat)
                        } else {
                            Sfx::GibSplat
                        };
                        emit_sfx(&mut sfx, splat);
                        if survived {
                            // `MookBigGuy.Knock`: heavy resistance (`xI / 20`, `yI / 5`).
                            if kind.is_heavy() {
                                mook.vel.x = (mook.vel.x + hit_dir * 8.0).clamp(-200.0, 200.0);
                            }
                        } else {
                            mook.alive = false;
                            let who = Victim::of(extra.as_deref());
                            credit.give(bullet_entity);
                            if let Some(para) =
                                extra.as_deref_mut().and_then(|e| e.parachute.take())
                            {
                                commands.entity(para).try_despawn();
                            }
                            let silent = is_silent(bullet.def.class, strike_box);
                            let impulse = if strike_box.is_some() {
                                blow
                            } else if is_dragon_main {
                                Vec2::new(
                                    bullet.vel.x,
                                    crate::player::bros::toll_broad::MAIN_KNOCK_Y,
                                )
                            } else if is_blade {
                                Vec2::new(hit_dir * (140.0 + unit_dmg as f32 * 18.0), 130.0)
                            } else if silent {
                                Vec2::ZERO
                            } else {
                                gore::thrown_by(bullet.vel)
                            };
                            if !silent && bleeds {
                                gore::bleed(&mut vfx, kind, feet, impulse);
                            }
                            if matches!(kind, MookKind::Suicide | MookKind::Jetpack) {
                                booms.write(crate::player::Explosion {
                                    pos: mpos,
                                    radius: 40.0,
                                    damage: SUICIDE_DAMAGE,
                                });
                                gore::blow_apart(&mut vfx, who, feet);
                            } else {
                                if kind == MookKind::Grenadier
                                    && bleeds
                                    && let Some(sprites) = sprites.as_deref()
                                {
                                    drop_grenade(&mut commands, sprites, feet, impulse.x);
                                }
                                spawn_mook_corpse(
                                    &mut commands,
                                    sprites.as_deref(),
                                    mpos,
                                    impulse,
                                    mook.facing,
                                    who,
                                    (!silent).then_some(pre_hp - unit_dmg),
                                );
                            }
                            commands.entity(entity).try_despawn();
                            commands.entity(mook.gun).try_despawn();
                            emit_sfx(&mut sfx, kind.voice(Sfx::MookDeath));
                        }
                        if let (Some(sb), Some(sh)) = (strike_box, strikes.as_deref_mut()) {
                            sh.hits.push(crate::player::StrikeHit {
                                tag: sb.tag,
                                target: entity,
                                pos: feet_of(tf, SPRITE_OFFSET_Y),
                                killed: !survived,
                                max_hp,
                            });
                        }
                    }
                    any_hit = true;
                    hit_pos = sp;
                    let is_heavy_mook = extra.as_deref().is_some_and(|e| e.kind.is_heavy());
                    if let Some(spear) = predabro_spear.as_deref_mut() {
                        if is_heavy_mook {
                            // `PredabroSpear.HitUnits` (`PredabroSpear.cs:135-146`):
                            // stick 5 px deep into heavy units instead of despawning.
                            let dir = if bullet.vel.x >= 0.0 { 1.0 } else { -1.0 };
                            spear.stuck = true;
                            spear.stuck_cell = None;
                            spear.stuck_victim = Some(entity);
                            spear.just_stuck_at = Some(sp);
                            bullet.vel = Vec2::ZERO;
                            bullet.life = f32::INFINITY;
                            bullet.pierce_left = 0;
                            bullet_tf.translation.x =
                                sp.x - dir * crate::player::bros::brodator::SPEAR_STICK_OFFSET;
                            bullet_tf.translation.y = sp.y;
                            emit_vfx(
                                &mut vfx,
                                VfxEvent::ProjectilePop {
                                    pos: sp,
                                    large: false,
                                },
                            );
                            break;
                        }
                        bullet.life += crate::player::bros::brodator::SPEAR_UNIT_LIFE_BONUS;
                    }
                    bullet.pierce_left -= 1;
                    if let Some(sw) = shock_wave.as_deref_mut() {
                        bullet.def.damage = (bullet.def.damage - 1).max(1);
                        sw.last_pierce = bullet.pierce_left;
                    }
                    if bullet.pierce_left <= 0 {
                        consumed = true;
                    }
                }
            }
            for (entity, mut evil, tf, mut sai) in &mut evils {
                if consumed
                    || !evil.alive
                    || hit_evils.contains(&entity)
                    || sw_hits.as_deref().is_some_and(|hl| hl.0.contains(&entity))
                    || dragon_pellet
                        .as_deref()
                        .is_some_and(|dp| dp.hit.contains(&entity))
                {
                    continue;
                }
                if sai.as_deref().is_some_and(|s| s.invuln > 0.0) {
                    continue;
                }
                let is_in_reach = rect_contains(
                    tf.translation.truncate() - Vec2::new(0.0, 2.0),
                    Vec2::new(11.0, 13.0) + bhalf,
                    sp,
                );
                let size = MookKind::Regular.unit_size();
                let is_near = || gap(feet_of(tf, SPRITE_OFFSET_Y), size).is_some();
                if is_in_reach && (!is_knife || is_near()) {
                    hit_evils.push(entity);
                    let pre_hp = evil.health.max(3);
                    let dmg = if dragon_pellet.is_some()
                        && bullet.def.class == "FlameShotgunProjectile"
                    {
                        crate::player::bros::toll_broad::MAIN_UNIT_DAMAGE
                    } else {
                        bullet.def.damage.max(1)
                    };
                    let force_vel = strike_box.map(|sb| sb.force).unwrap_or(bullet.vel);
                    evil.health -= dmg;
                    if evil.health <= 0 {
                        evil.alive = false;
                        emit_sfx(&mut sfx, Sfx::SatanDeath);
                        let pos = tf.translation.truncate();
                        if dmg >= 6 || sai.is_none() {
                            // `Satan.Gib`: overkill/heavy shot gibs instantly with 8 EvilParticles.
                            commands.entity(entity).try_despawn();
                            emit_sfx(&mut sfx, Sfx::GibSplat);
                            emit_vfx(
                                &mut vfx,
                                VfxEvent::GibSplat {
                                    pos,
                                    vel: force_vel * 0.4,
                                },
                            );
                            emit_vfx(&mut vfx, VfxEvent::EvilSpunk { pos, count: 8 });
                        } else if let Some(s) = sai.as_deref_mut() {
                            // `Satan.AnimateDeath`: falls to ground then plays 22-frame
                            // dramatic soul-disintegration animation (`cols 25..45`).
                            s.using_special = false;
                            s.vel_x = if force_vel.x.abs() > 1.0 {
                                force_vel.x.signum() * 55.0
                            } else {
                                -s.facing * 45.0
                            };
                            evil.vel_y = 95.0;
                            s.dead_frames = 0;
                            s.death_frame = 0;
                            s.death_counter = 0.0;
                            emit_vfx(
                                &mut vfx,
                                VfxEvent::BloodBurst {
                                    pos,
                                    count: 8,
                                    big: false,
                                },
                            );
                        }
                    } else if let Some(s) = sai.as_deref_mut() {
                        // `Satan.BackSomersault`: cancels laugh, panics and flees away!
                        s.using_special = false;
                        s.panic_timer = 1.6;
                        if force_vel.x.abs() > 1.0 {
                            s.flee_dir = force_vel.x.signum();
                        } else {
                            s.flee_dir = -s.facing;
                        }
                        if evil.vel_y == 0.0 {
                            evil.vel_y = 135.0;
                        }
                        emit_vfx(
                            &mut vfx,
                            VfxEvent::BloodBurst {
                                pos: tf.translation.truncate(),
                                count: 3,
                                big: false,
                            },
                        );
                    }
                    if let (Some(sb), Some(sh)) = (strike_box, strikes.as_deref_mut()) {
                        sh.hits.push(crate::player::StrikeHit {
                            tag: sb.tag,
                            target: entity,
                            pos: feet_of(tf, SPRITE_OFFSET_Y),
                            killed: !evil.alive,
                            max_hp: pre_hp,
                        });
                    }
                    any_hit = true;
                    hit_pos = sp;
                    bullet.pierce_left -= 1;
                    if let Some(sw) = shock_wave.as_deref_mut() {
                        bullet.def.damage = (bullet.def.damage - 1).max(1);
                        sw.last_pierce = bullet.pierce_left;
                    }
                    if bullet.pierce_left <= 0 {
                        consumed = true;
                    }
                }
            }
            // `Map.HitUnits` does not leave out the dead. A blow that goes on
            // has hit a fresh body already. Slime flies past them.
            if consumed || is_acid {
                continue;
            }
            let goes_on = !is_knife && (is_blade || bullet.pierce_left > 1);
            for (entity, mut corpse, tf, undead, bursting, hangs) in &mut bodies {
                let feet = corpse.feet(tf);
                if goes_on && !hangs && corpse.time < FRESH_BODY_TIME
                    || bursting.as_deref().is_some_and(Bursting::is_safe)
                    || hit_mooks.contains(&entity)
                    || sw_hits.as_deref().is_some_and(|hl| hl.0.contains(&entity))
                    || dragon_pellet
                        .as_deref()
                        .is_some_and(|dp| dp.hit.contains(&entity))
                {
                    continue;
                }
                let size = corpse.kind.unit_size();
                let is_in_reach = if is_blade {
                    rect_contains(feet + Vec2::new(0.0, 7.0), size + bhalf, sp)
                } else {
                    is_shot(feet, size, sp)
                };
                if !prey.map_or(is_in_reach, |prey| prey == Some(entity)) {
                    continue;
                }
                hit_mooks.push(entity);
                let damage = bullet.def.damage.max(1);
                // `canGib`: a knife does the dead no harm.
                let harm = if is_knife { 0 } else { damage };
                if is_blade {
                    gore::cut(&mut vfx, corpse.kind, feet, damage, blow);
                } else {
                    gore::gush(&mut vfx, corpse.kind, feet, sp.y, bullet.vel);
                }
                if let Some(mut bursting) = bursting {
                    bursting.hurt(harm);
                } else {
                    corpse.vel = if strike_box.is_some() {
                        blow
                    } else {
                        gore::thrown_by(blow)
                    };
                    corpse.blow = blow;
                    corpse.grounded = false;
                    corpse.time = 0.0;
                }
                corpse.hp -= harm;
                gore::bleed(&mut vfx, corpse.kind, feet, corpse.vel);
                if let (Some(sb), true) = (strike_box, is_knife)
                    && let Some(sh) = strikes.as_deref_mut()
                {
                    sh.hits.push(sb.hit(entity, feet, 1));
                }
                if let Some(mut undead) = undead {
                    undead.doze();
                    if is_silent(bullet.def.class, strike_box) {
                        commands.entity(entity).remove::<Undead>();
                        corpse.life = CORPSE_LIFE;
                    }
                }
                emit_sfx(&mut sfx, Sfx::GibSplat);
                any_hit = true;
                hit_pos = sp;
                bullet.pierce_left -= 1;
                consumed |= bullet.pierce_left <= 0;
            }
        }
        if consumed && !predabro_spear.as_deref().is_some_and(|s| s.stuck) {
            end_shot(
                &mut commands,
                &mut sfx,
                &mut vfx,
                bullet_entity,
                &bullet.def,
                hit_pos,
            );
        } else if any_hit {
            if let Some(dp) = dragon_pellet.as_deref_mut() {
                dp.hit.extend(hit_mooks);
                dp.hit.extend(hit_evils);
            } else if shock_wave.is_some() {
                if let Some(hl) = sw_hits.as_deref_mut() {
                    hl.0.extend(hit_mooks);
                    hl.0.extend(hit_evils);
                } else {
                    let mut list = hit_mooks;
                    list.extend(hit_evils);
                    commands
                        .entity(bullet_entity)
                        .insert(ShockWaveHitList(list));
                }
            } else {
                bullet.hit_cooldown = 0.1;
            }
        }
    }

    if let Some(sh) = strikes.as_deref_mut() {
        sh.enemies.clear();
        for (entity, mook, tf, _) in &mooks {
            if mook.alive {
                sh.enemies.push((entity, feet_of(tf, SPRITE_OFFSET_Y)));
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn update_pure_evil(
    mut commands: Commands,
    time: Res<Time>,
    grid: Option<Res<TerrainGrid>>,
    clock: EnemyClock,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    player_q: Query<&Transform, (With<Player>, Without<PureEvil>)>,
    mut evil_q: Query<(
        Entity,
        &mut PureEvil,
        Option<&mut SatanAi>,
        &mut Transform,
        &mut Sprite,
    )>,
) {
    if clock.cutscene.is_some_and(|c| c.active)
        || clock.fail.is_some_and(|f| f.active)
        || clock.hitstop.is_some_and(|h| h.active())
    {
        return;
    }
    let slow = if clock.time_slow.is_some_and(|ts| ts.timer > 0.0) {
        0.25
    } else {
        1.0
    };
    let dt = time.delta_secs().clamp(0.0, 0.05) * slow;
    let player_pos = player_q.single().ok().map(|tf| tf.translation.truncate());
    for (entity, mut evil, mut ai_opt, mut tf, mut sprite) in &mut evil_q {
        let mut feet = feet_of(&tf, SPRITE_OFFSET_Y);

        // `Satan.AnimateDeath` (`Satan.cs:135-169`): dead Satan falls (col 4),
        // lies flat for 6 frames (col 5), then plays the 22-frame soul-leaving
        // disintegration (`cols 25..45`) shooting dark `EvilSpunk` wisps!
        if !evil.alive {
            let Some(ai) = ai_opt.as_deref_mut() else {
                commands.entity(entity).try_despawn();
                continue;
            };
            let mut grounded = true;
            if let Some(grid) = grid.as_deref() {
                grounded = standing_on_solid(grid, feet, MOOK_HALF.x) && evil.vel_y <= 0.0;
                if !grounded || ai.vel_x.abs() > 1.0 {
                    evil.vel_y = (evil.vel_y - MOOK_GRAVITY * dt).max(MOOK_MAX_FALL);
                    let (moved, hit_x, hit_y) = move_and_collide(
                        grid,
                        feet,
                        MOOK_HALF,
                        Vec2::new(ai.vel_x * dt, evil.vel_y * dt),
                    );
                    if hit_x {
                        ai.vel_x = 0.0;
                    }
                    if hit_y && evil.vel_y < 0.0 {
                        evil.vel_y = 0.0;
                        ai.vel_x *= 0.4;
                        grounded = true;
                    }
                    feet = moved;
                    tf.translation.x = moved.x;
                    tf.translation.y = moved.y + SPRITE_OFFSET_Y;
                    if moved.y < -TILE * 3.0 {
                        commands.entity(entity).try_despawn();
                        continue;
                    }
                }
            }
            if !grounded {
                ai.dead_frames = 0;
                sprite.rect = Some(frame_rect(4, 0, 32.0));
                continue;
            }
            ai.vel_x = 0.0;
            ai.death_counter += dt;
            if ai.dead_frames <= 6 {
                sprite.rect = Some(frame_rect(5, 0, 32.0));
                while ai.death_counter >= 0.055 {
                    ai.death_counter -= 0.055;
                    ai.dead_frames += 1;
                    if ai.dead_frames > 6 {
                        ai.invuln = 99.0;
                        ai.death_frame = 0;
                        break;
                    }
                }
            } else {
                while ai.death_counter >= 0.055 {
                    ai.death_counter -= 0.055;
                    ai.death_frame += 1;
                    if ai.death_frame % 3 == 1 && ai.evil_spunk_count < 8 {
                        ai.evil_spunk_count += 1;
                        emit_vfx(
                            &mut vfx,
                            VfxEvent::EvilSpunk {
                                pos: tf.translation.truncate(),
                                count: 1,
                            },
                        );
                    }
                }
                if ai.death_frame > 21 {
                    commands.entity(entity).try_despawn();
                } else {
                    let col = (25 + ai.death_frame).min(45) as usize;
                    sprite.rect = Some(frame_rect(col, 0, 32.0));
                }
            }
            continue;
        }

        // `Satan.FadeInMysteriously` (`Satan.cs:76-92`): 18-frame row-1 materialization.
        if let Some(ai) = ai_opt.as_deref_mut()
            && ai.fade_in_frames > 0
        {
            ai.invuln = 0.2;
            ai.fade_counter += dt;
            while ai.fade_counter >= 0.0445 && ai.fade_in_frames > 0 {
                ai.fade_counter -= 0.0445;
                let col = (35 - ai.fade_in_frames).clamp(17, 34) as usize;
                sprite.rect = Some(frame_rect(col, 1, 32.0));
                ai.fade_in_frames -= 1;
                if ai.fade_in_frames <= 0 {
                    ai.invuln = 0.0;
                }
            }
            continue;
        }

        let mut running = false;
        if let Some(ai) = ai_opt.as_deref_mut() {
            if ai.invuln > 0.0 {
                ai.invuln = (ai.invuln - dt).max(0.0);
            }
            let dist_to_player = player_pos
                .map(|p| p.distance(tf.translation.truncate()))
                .unwrap_or(9999.0);
            let sees_player = player_pos.is_some_and(|pp| {
                dist_to_player < 230.0
                    && (pp.y - tf.translation.y).abs() < 96.0
                    && grid.as_deref().is_none_or(|g| {
                        !sweep_solid_centered(g, tf.translation.truncate(), pp, Vec2::splat(2.0))
                    })
            });

            if ai.panic_timer > 0.0 {
                // Panicked flight after being hit (`Satan.BackSomersault`).
                ai.panic_timer = (ai.panic_timer - dt).max(0.0);
                ai.using_special = false;
                ai.vel_x = ai.flee_dir * 92.0;
                ai.facing = ai.flee_dir;
                running = true;
            } else if ai.using_special {
                // `SatanAI.GetInput`: instead of firing a gun, Satan stands in
                // place and laughs maniacally (`Satan.AnimateSpecial`, cols 17..20)!
                ai.vel_x = 0.0;
                if let Some(pp) = player_pos {
                    let dx = pp.x - feet.x;
                    if dx.abs() > 4.0 {
                        ai.facing = dx.signum();
                    }
                }
            } else if sees_player {
                // Trigger maniacal laugh (`special1 = true`, `PlaySpecialSound(0.4f)`).
                ai.using_special = true;
                ai.laugh_frame = 0;
                ai.laugh_count = 0;
                evil.anim_counter = 0.0;
                ai.vel_x = 0.0;
                if let Some(pp) = player_pos {
                    let dx = pp.x - feet.x;
                    if dx.abs() > 4.0 {
                        ai.facing = dx.signum();
                    }
                }
                emit_sfx(&mut sfx, Sfx::SatanLaugh);
            } else {
                // Calm rooftop patrol near the final checkpoint.
                ai.patrol_timer -= dt;
                if ai.patrol_timer <= 0.0 {
                    if ai.vel_x.abs() > 1.0 {
                        ai.vel_x = 0.0;
                        ai.patrol_timer = 1.4;
                    } else {
                        if (feet.x - ai.home_x).abs() > 44.0 {
                            ai.flee_dir = (ai.home_x - feet.x).signum();
                        } else {
                            ai.flee_dir = -ai.flee_dir;
                        }
                        ai.facing = ai.flee_dir;
                        ai.vel_x = ai.flee_dir * 52.0;
                        ai.patrol_timer = 0.85;
                    }
                }
                running = ai.vel_x.abs() > 1.0;
            }
            sprite.flip_x = ai.facing < 0.0;
        }

        if let Some(grid) = grid.as_deref() {
            let vx = ai_opt.as_deref().map(|a| a.vel_x).unwrap_or(0.0);
            let grounded_before = standing_on_solid(grid, feet, MOOK_HALF.x);
            if !grounded_before || evil.vel_y != 0.0 || vx.abs() > 0.1 {
                if !grounded_before || evil.vel_y != 0.0 {
                    evil.vel_y = (evil.vel_y - MOOK_GRAVITY * dt).max(MOOK_MAX_FALL);
                }
                let (moved, hit_x, hit_y) =
                    move_and_collide(grid, feet, MOOK_HALF, Vec2::new(vx * dt, evil.vel_y * dt));
                if let Some(ai) = ai_opt.as_deref_mut() {
                    let ledge_ahead = grounded_before
                        && vx.abs() > 1.0
                        && !standing_on_solid(
                            grid,
                            Vec2::new(moved.x + vx.signum() * 8.0, moved.y),
                            MOOK_HALF.x,
                        );
                    if hit_x || ledge_ahead {
                        ai.flee_dir = -ai.flee_dir;
                        ai.vel_x = 0.0;
                    }
                }
                tf.translation.x = moved.x;
                tf.translation.y = moved.y + SPRITE_OFFSET_Y;
                if hit_y && evil.vel_y < 0.0 {
                    evil.vel_y = 0.0;
                }
                if moved.y < -TILE * 3.0 {
                    evil.alive = false;
                    commands.entity(entity).try_despawn();
                    continue;
                }
            }
        }

        if let Some(ai) = ai_opt.as_deref_mut() {
            if ai.using_special {
                // `Satan.AnimateSpecial` (`Satan.cs:54-73`): `frameRate = 0.0333`,
                // cols `17..20`, 15 frames per cycle x 8 cycles.
                evil.anim_counter += dt;
                while evil.anim_counter >= 0.0333 {
                    evil.anim_counter -= 0.0333;
                    let col = 17 + (ai.laugh_frame % 4) as usize;
                    sprite.rect = Some(frame_rect(col, 0, 32.0));
                    ai.laugh_frame += 1;
                    if ai.laugh_frame >= 15 {
                        ai.laugh_frame = 0;
                        ai.laugh_count += 1;
                        if ai.laugh_count > 8 {
                            ai.using_special = false;
                            ai.laugh_count = 0;
                            ai.patrol_timer = 0.4;
                            sprite.rect = Some(frame_rect(0, 0, 32.0));
                            break;
                        }
                    }
                }
            } else if running {
                // `Satan.AnimateRunning` (`Satan.cs:40-52`): `frameRate = 0.044455`,
                // cols `1..3` on row 0!
                ai.run_counter += dt;
                while ai.run_counter >= 0.044455 {
                    ai.run_counter -= 0.044455;
                    ai.run_frame += 1;
                    if ai.run_frame % 2 == 0 {
                        let feet = feet_of(&tf, SPRITE_OFFSET_Y);
                        emit_vfx(&mut vfx, run_dust(feet, ai.facing, false));
                    }
                }
                let col = 1 + (ai.run_frame.max(0) % 3) as usize;
                sprite.rect = Some(frame_rect(col, 0, 32.0));
            } else {
                sprite.rect = Some(frame_rect(0, 0, 32.0));
            }
        } else {
            sprite.rect = Some(frame_rect(0, 0, 32.0));
        }
    }
}

/// `Gib` of an enemy under a heavy load.
fn crush(
    commands: &mut Commands,
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
    who: Victim,
    feet: Vec2,
) {
    let Victim { kind, headless, .. } = who;
    match kind {
        MookKind::UndeadBomber | MookKind::AlienMelter => blow_up(commands, kind, feet, true),
        MookKind::LostSoul => lost_soul::go_off(commands, feet, true),
        _ if kind.is_boomer() => boomer::squash(commands, kind, feet),
        _ => {
            let gibs = VfxEvent::Gibs {
                kind,
                headless,
                feet,
                vel: Vec2::ZERO,
                crushed: true,
            };
            emit_vfx(vfx, gibs);
        }
    }
}

fn trigger_suicide_detonation(
    commands: &mut Commands,
    who: Victim,
    pos: Vec2,
    booms: &mut Option<ResMut<Messages<crate::player::Explosion>>>,
    enemy_booms: &mut Option<ResMut<Messages<crate::player::EnemyExplosion>>>,
    sfx: &mut Option<ResMut<Messages<Sfx>>>,
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
) {
    if matches!(who.kind, MookKind::UndeadBomber | MookKind::AlienMelter) {
        blow_up(commands, who.kind, pos, false);
        return;
    }
    let blast_pos = pos + Vec2::new(0.0, 10.0);
    if let Some(b) = booms.as_deref_mut() {
        b.write(crate::player::Explosion {
            pos: blast_pos,
            radius: 40.0,
            damage: SUICIDE_DAMAGE,
        });
    }
    if let Some(eb) = enemy_booms.as_deref_mut() {
        eb.write(crate::player::EnemyExplosion {
            pos: blast_pos,
            radius: 40.0,
            damage: SUICIDE_DAMAGE,
        });
    }
    commands.spawn((
        FirePatch::new(3.0, 2),
        Transform::from_xyz(pos.x, pos.y, 0.0),
    ));
    emit_vfx(
        vfx,
        VfxEvent::Explosion {
            pos: blast_pos,
            radius: 40.0,
        },
    );
    emit_vfx(vfx, VfxEvent::BarrelSparks { pos: blast_pos });
    gore::blow_apart(vfx, who, pos);
    emit_sfx(sfx, Sfx::MookDeath);
}

#[allow(clippy::too_many_arguments)]
pub fn update_mooks(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    sprites: Res<DoodadSprites>,
    clock: EnemyClock,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mut player_q: Query<
        (&Transform, Option<&PlayerIntro>, Option<&mut PlayerLife>),
        (With<Player>, Without<crate::player::TurkeyLure>),
    >,
    decoy_q: Query<
        (&Transform, Option<&Villager>),
        (
            Or<(With<crate::player::HologramDecoy>, With<Villager>)>,
            Without<Player>,
            Without<Mook>,
            Without<MookGun>,
            Without<MookParachute>,
            Without<crate::player::TurkeyLure>,
        ),
    >,
    turkey_q: Query<
        &Transform,
        (
            With<crate::player::TurkeyLure>,
            Without<Player>,
            Without<Mook>,
            Without<MookGun>,
            Without<MookParachute>,
            Without<crate::player::HologramDecoy>,
        ),
    >,
    mut mook_q: Query<
        (
            Entity,
            &mut Mook,
            Option<&mut MookExtra>,
            &mut Transform,
            &mut Sprite,
            &mut Idle,
            Option<&mut Led>,
            Option<&mut Scout>,
        ),
        (
            With<Mook>,
            Without<ThrownMook>,
            Without<Strung>,
            Without<Rising>,
            Without<Feast>,
            Without<Growing>,
            Without<Lifted>,
            Without<Leap>,
            Without<Dangling>,
            Without<MookGun>,
            Without<MookParachute>,
            Without<Player>,
            Without<crate::player::TurkeyLure>,
        ),
    >,
    mut gun_q: Query<
        (&mut Transform, &mut Sprite, &mut Visibility),
        (
            With<MookGun>,
            Without<Mook>,
            Without<MookParachute>,
            Without<Player>,
            Without<crate::player::TurkeyLure>,
        ),
    >,
    mut para_q: Query<
        (Entity, &MookParachute, &mut Transform),
        (
            Without<Mook>,
            Without<MookGun>,
            Without<Player>,
            Without<crate::player::HologramDecoy>,
            Without<crate::player::TurkeyLure>,
        ),
    >,
    mut riders: Query<
        (&mut OnBack, &Transform),
        (
            Without<Mook>,
            Without<MookGun>,
            Without<MookParachute>,
            Without<Player>,
        ),
    >,
    camera: Query<
        &Transform,
        (
            With<ParallaxCamera>,
            Without<Mook>,
            Without<MookGun>,
            Without<MookParachute>,
        ),
    >,
    (mut booms, mut enemy_booms): (
        Option<ResMut<Messages<crate::player::Explosion>>>,
        Option<ResMut<Messages<crate::player::EnemyExplosion>>>,
    ),
) {
    if clock.cutscene.is_some_and(|c| c.active)
        || clock.fail.is_some_and(|f| f.active)
        || clock.hitstop.is_some_and(|h| h.active())
    {
        return;
    }
    let slow = if clock.time_slow.is_some_and(|ts| ts.timer > 0.0) {
        0.25
    } else {
        1.0
    };
    let dt = time.delta_secs().clamp(0.0, 0.0334) * slow;
    let boarded = clock.extraction.is_some_and(|e| e.is_boarded());
    let stealthed = clock.buffs.as_ref().is_some_and(|b| b.hides_player());
    let forget_player = clock
        .buffs
        .as_ref()
        .is_some_and(|b| b.double_bro_seven.forget_mooks_pending);
    if forget_player {
        for (_, mut mook, mut extra, _, _, _, _, scout) in &mut mook_q {
            if !mook.alive {
                continue;
            }
            mook.fire_timer = mook.fire_timer.max(1.2);
            if let Some(ex) = extra.as_deref_mut() {
                ex.attracted = false;
                ex.suicide_armed = false;
                ex.guard = None;
            }
            if let Some(mut scout) = scout {
                scout.forget();
            }
        }
    }
    let mut targets: Vec<Vec2> = Vec::new();
    let mut hero_feet: Option<Vec2> = None;
    let piloted_tank = clock
        .buffs
        .as_deref()
        .and_then(|b| b.tank_bro.piloting)
        .is_some();
    let hero_invuln = clock.buffs.as_deref().is_some_and(|b| b.is_invulnerable());
    let hero_metal = clock.buffs.as_deref().is_some_and(|b| b.metal_timer > 0.0);
    let hero_deflecting = clock
        .buffs
        .as_deref()
        .is_some_and(|b| b.deflect_timer > 0.0);
    if !boarded
        && !stealthed
        && let Ok((tf, intro, life)) = player_q.single()
        && !intro.is_some_and(|i| i.pending)
        && !life.is_some_and(|l| l.dead)
    {
        let hf = feet_of(tf, SPRITE_OFFSET_Y);
        targets.push(hf);
        hero_feet = Some(hf);
    }
    let mut hero_melee_hit = false;
    let mut rider_melee_hit = None;
    let rider_feet = riders
        .single()
        .ok()
        .map(|(_, tf)| feet_of(tf, SPRITE_OFFSET_Y));
    // `Map.HitLivingUnits`: a blow hits one unit, so it hurts the mook on the
    // hero's back only where it does not reach the hero.
    let meets = |reaches: &dyn Fn(Vec2) -> bool| {
        let hero = hero_feet.is_some_and(reaches);
        (hero, !hero && rider_feet.is_some_and(reaches))
    };
    for (tf, villager) in &decoy_q {
        if villager.is_none_or(|villager| villager.is_on_screen) {
            targets.push(feet_of(tf, SPRITE_OFFSET_Y));
        }
    }
    let turkeys: Vec<Vec2> = turkey_q
        .iter()
        .map(|tf| tf.translation.truncate())
        .collect();

    let view = camera.single().ok();
    // Collect currently burning Mook positions for `Mook.BurnOthers` fire spread.
    let burning_positions: Vec<(Entity, Vec2)> = mook_q
        .iter()
        .filter(|(_, m, ex, ..)| m.alive && ex.as_deref().is_some_and(|e| e.burning > 0.0))
        .map(|(e, _, _, tf, ..)| (e, tf.translation.truncate()))
        .collect();

    for (entity, mut mook, mut extra, mut tf, mut sprite, mut idle, mut led, scout) in &mut mook_q {
        if !mook.alive {
            continue;
        }
        let kind_init = extra.as_deref().map(|e| e.kind).unwrap_or_default();
        let mut pos = feet_of(&tf, kind_init.frame_dims().2);
        // `DisableWhenOffCamera`, which the warlock switches off.
        let is_still = mook.grounded || kind_init.is_hoverer();
        if is_still
            && kind_init != MookKind::Warlock
            && view.is_some_and(|view| !is_near(view, pos, ACTIVE_MARGIN))
        {
            continue;
        }

        // `Mook.BurnOthers`: catch fire if brushing past another burning Mook.
        if let Some(ex) = extra.as_deref_mut()
            && ex.burning <= 0.0
        {
            let my_center = tf.translation.truncate();
            if burning_positions
                .iter()
                .any(|&(other, opos)| other != entity && opos.distance(my_center) <= 16.0)
            {
                ex.burning = 2.2;
                ex.panic = 2.2;
                ex.panic_dir = -mook.facing;
                emit_sfx(&mut sfx, ex.kind.voice(Sfx::MookPanic));
            }
        }

        // Tick burning, panic & dance timers.
        let mut burning = false;
        let mut panicking = false;
        let mut dancing = false;
        let mut burn_expired = false;
        if let Some(ex) = extra.as_deref_mut() {
            if ex.burning > 0.0 {
                burning = true;
                ex.burning = (ex.burning - dt).max(0.0);
                ex.burn_vfx -= dt;
                if ex.burn_vfx <= 0.0 {
                    ex.burn_vfx = 0.11;
                    emit_vfx(
                        &mut vfx,
                        VfxEvent::FlamePuff {
                            pos: pos + Vec2::new(0.0, 14.0),
                        },
                    );
                }
                if ex.burning <= 0.0 {
                    // `canBeSetOnFire`.
                    burn_expired = ex.kind != MookKind::HellBigGuy;
                }
            }
            if ex.panic > 0.0 {
                panicking = true;
                ex.panic = (ex.panic - dt).max(0.0);
            }
            if ex.dance > 0.0 {
                dancing = true;
                ex.dance = (ex.dance - dt).max(0.0);
            }
        }
        let who = Victim::of(extra.as_deref());
        if burn_expired {
            mook.alive = false;
            if let Some(para) = extra.as_deref_mut().and_then(|e| e.parachute.take()) {
                commands.entity(para).try_despawn();
            }
            commands.entity(entity).try_despawn();
            commands.entity(mook.gun).try_despawn();
            if kind_init.is_bomber() {
                // `MookSuicide.StopBurning -> MakeEffects` (`MookSuicide.cs:496`):
                // ignited dynamite bomber detonates when its burn expires.
                trigger_suicide_detonation(
                    &mut commands,
                    who,
                    pos,
                    &mut booms,
                    &mut enemy_booms,
                    &mut sfx,
                    &mut vfx,
                );
            } else {
                let cpos = tf.translation.truncate();
                spawn_mook_corpse(
                    &mut commands,
                    Some(&sprites),
                    cpos,
                    Vec2::new(mook.facing * 90.0, 120.0),
                    mook.facing,
                    who,
                    Some(0),
                );
                emit_sfx(&mut sfx, kind_init.voice(Sfx::MookDeath));
                emit_sfx(&mut sfx, Sfx::GibSplat);
                gore::bleed(&mut vfx, kind_init, pos, Vec2::ZERO);
            }
            continue;
        }

        let stunned = mook.stun > 0.0;
        if stunned {
            mook.stun = (mook.stun - dt).max(0.0);
        } else if burning {
            sprite.color = Color::srgb(1.0, 0.52, 0.22);
        } else if sprite.color != Color::WHITE {
            sprite.color = Color::WHITE;
        }
        if kind_init == MookKind::LostSoul {
            // [`lost_soul::fly_souls`] moves it.
            continue;
        }

        // `SachelPackTurkey` (`Map.AttractMooks(X, Y, 200f, 100f)`): Mooks within
        // 200×100 px enter `MentalState.Attracted`, forget the hero, do not shoot,
        // and walk straight up to the delicious turkey decoy!
        let lure = extra.as_deref().and_then(|e| e.lure);
        let attracted_turkey = if stunned || dancing || panicking || burning {
            None
        } else if lure.is_some() {
            lure
        } else {
            turkeys
                .iter()
                .copied()
                .filter(|t| {
                    (t.x - pos.x).abs() <= crate::player::bros::macbrover::TURKEY_ATTRACT_X + 8.0
                        && (t.y - (pos.y + 8.0)).abs()
                            <= crate::player::bros::macbrover::TURKEY_ATTRACT_Y + 8.0
                })
                .min_by(|a, b| {
                    a.distance_squared(pos)
                        .partial_cmp(&b.distance_squared(pos))
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
        };

        // Hologram decoys and the hero are equally valid alert targets when
        // within range and unobstructed by solid terrain (superseded by turkey lure).
        let sight_x = match kind_init {
            MookKind::Scout | MookKind::AlienBrute => 300.0,
            MookKind::AlienMelter => 240.0,
            _ => 180.0,
        };
        // `sightRangeY` of the scout and the brute, who see only what is in front
        // of them.
        let facing = mook.facing;
        let notices = |d: Vec2| match kind_init {
            MookKind::Scout | MookKind::AlienBrute => {
                (d.y - 10.0).abs() <= 20.0 && d.x * facing > -5.0
            }
            MookKind::AlienMelter => d.y.abs() <= 32.0,
            // [`crate::warlock::cast_spells`], [`boomer::vomit_at_hero`] and
            // [`crate::hell_brute::raise_flames`] look for the hero.
            MookKind::Warlock | MookKind::HellBigGuy => false,
            kind => !kind.is_boomer(),
        };
        let target = if stunned || dancing || panicking || burning || attracted_turkey.is_some() {
            None
        } else {
            let eye = pos + Vec2::new(0.0, 10.0);
            targets
                .iter()
                .copied()
                .filter(|p| {
                    let d = *p - pos;
                    d.x.abs() < sight_x
                        && d.y.abs() < 90.0
                        && notices(d)
                        && !sweep_solid_centered(
                            &grid,
                            eye,
                            *p + Vec2::new(0.0, 10.0),
                            Vec2::splat(2.0),
                        )
                        && door_on_way(&grid, eye, *p + Vec2::new(0.0, 10.0)).is_none()
                })
                .min_by(|a, b| {
                    a.distance_squared(pos)
                        .partial_cmp(&b.distance_squared(pos))
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
        };
        let target = match (scout, target) {
            (Some(mut scout), Some(hero)) => {
                // `PolymorphicAI.LookForPlayer`.
                if view.is_none_or(|view| is_near(view, pos, Vec2::splat(-8.0))) {
                    scout.alert(hero, Some(hero));
                }
                None
            }
            (_, target) => target,
        };
        let (alert, dx) = match target {
            Some(p) => (true, p.x - pos.x),
            None => (false, 0.0),
        };
        let kind = extra.as_deref().map(|e| e.kind).unwrap_or_default();
        let on_chute = extra.as_deref().is_some_and(|e| e.parachute.is_some());
        let mut fires_blindly = false;
        if let Some(ex) = extra.as_deref_mut()
            && let Some(guard) = &mut ex.guard
        {
            if panicking || burning || dancing || attracted_turkey.is_some() {
                ex.guard = None;
            } else if alert {
                guard.see_hero(dx.signum());
            } else if !stunned {
                let chances = [0.0, 1.7].map(|salt| chance(time.elapsed_secs() + pos.x + salt));
                match guard.think(kind, chances, dt) {
                    Some(Thought::Fire) => fires_blindly = true,
                    Some(Thought::CalmDown) => ex.guard = None,
                    None => {}
                }
            }
        }
        let guard = extra.as_deref().and_then(|ex| ex.guard);
        let led_by = led.as_deref_mut().and_then(|led| led.keys.take());
        let led_by = led_by.filter(|_| !on_chute);
        let mut keys = None;
        let mut dir: f32 = 0.0;
        let mut detonate_suicide = false;
        let mut charging_suicide = false;
        let mut is_ball = false;
        let mut touches_hero = false;
        let mut touches_rider = false;
        let mut at_rest = false;
        let hunting = extra.as_deref().is_some_and(|e| e.brute.on);
        if stunned || dancing {
            // FlashBang / Freeze stun or Mariachi dance: stand still, no turning or firing.
            if hunting && let Some(ex) = extra.as_deref_mut() {
                ex.brute.halt((ex.brute.rest - dt).max(0.0));
            }
        } else if kind.is_bomber()
            && (alert
                || extra
                    .as_deref()
                    .is_some_and(|e| e.suicide_armed || e.roused && hero_feet.is_some()))
        {
            // `MookSuicide` + `SuicideAI.cs`: screams, flashes red/white, charges
            // straight off ledges & ladder shafts at ~140 px/s with a 4.0 s fuse,
            // and detonates within 24 px of the hero (or when the fuse expires).
            charging_suicide = true;
            let is_undead = kind == MookKind::UndeadBomber;
            if let Some(ex) = extra.as_deref_mut() {
                if !ex.suicide_armed {
                    ex.suicide_armed = true;
                    ex.roused = false;
                    if !alert && let Some(hero) = hero_feet {
                        mook.facing = (hero.x - pos.x).signum();
                    }
                    ex.suicide_timer = 4.0;
                    emit_sfx(&mut sfx, kind.voice(Sfx::MookAlert));
                    if is_undead {
                        ex.suicide_timer = CHARGE_TIME;
                        emit_sfx(&mut sfx, Sfx::BomberCharge);
                    }
                    emit_vfx(
                        &mut vfx,
                        VfxEvent::AlertBubble {
                            pos: pos + Vec2::new(0.0, 28.0),
                        },
                    );
                }
                ex.suicide_timer -= dt;
                if ex.suicide_timer <= 0.0 {
                    detonate_suicide = true;
                }
                let prev_flash = ex.flash_timer;
                ex.flash_timer += dt;
                if (prev_flash / 0.045).floor() != (ex.flash_timer / 0.045).floor() {
                    let spark_pos = pos
                        + if is_undead {
                            Vec2::new(4.0 * mook.facing, 10.0)
                        } else {
                            Vec2::new(0.0, 14.0)
                        };
                    if !is_undead {
                        emit_vfx(&mut vfx, VfxEvent::FlamePuff { pos: spark_pos });
                    }
                    emit_vfx(&mut vfx, VfxEvent::BarrelSparks { pos: spark_pos });
                }
                sprite.color = if !is_undead && ((ex.flash_timer * 14.0) as i32) % 2 == 0 {
                    Color::srgb(1.0, 0.32, 0.28)
                } else {
                    Color::WHITE
                };
            }
            if alert {
                if dx.abs() > 2.0 {
                    mook.facing = dx.signum();
                }
                if !is_undead
                    && dx.abs() <= 24.0
                    && target.is_some_and(|t| (t.y - pos.y).abs() <= 24.0)
                {
                    detonate_suicide = true;
                }
            }
            if panicking && let Some(ex) = extra.as_deref() {
                mook.facing = ex.panic_dir;
            }
            dir = if mook.facing != 0.0 {
                mook.facing
            } else {
                -1.0
            };
        } else if kind == MookKind::AlienMelter
            && let Some(ex) = extra.as_deref_mut()
            && (ex.suicide_armed || mook.grounded && (alert || ex.roused && hero_feet.is_some()))
        {
            // `AlienMelterAI.GetInput`.
            charging_suicide = true;
            is_ball = true;
            if !ex.suicide_armed {
                ex.suicide_armed = true;
                if let Some(hero) = hero_feet.filter(|_| ex.roused && !alert) {
                    mook.facing = (hero.x - pos.x).signum();
                }
                ex.suicide_timer = melter::FUSE_TIME;
                (mook.frame, mook.frame_counter) = (0, 0.0);
                emit_sfx(&mut sfx, kind.voice(Sfx::MookAlert));
                emit_sfx(&mut sfx, Sfx::MelterCurl);
                let bubble = VfxEvent::AlertBubble {
                    pos: pos + Vec2::new(0.0, 28.0),
                };
                emit_vfx(&mut vfx, bubble);
            }
            ex.suicide_timer -= dt * melter::FUSE_SPEED;
            detonate_suicide = ex.suicide_timer <= 0.0;
            if alert && dx.abs() > 2.0 {
                mook.facing = dx.signum();
            }
            if panicking {
                mook.facing = ex.panic_dir;
            }
            if !melter::curls(ex.suicide_timer) {
                dir = mook.facing;
                let is_near = targets.iter().any(|&hero| {
                    let way = hero - pos;
                    way.x * dir > 0.0 && way.abs().cmple(melter::NEAR).all()
                });
                if is_near {
                    ex.suicide_timer = ex.suicide_timer.min(melter::NEAR_FUSE);
                }
            }
        } else if kind == MookKind::AlienBrute
            && attracted_turkey.is_none()
            && let Some(ex) = extra.as_deref_mut()
            && (alert || hunting || ex.brute.rest > 0.0)
        {
            let prey = targets.iter().copied().min_by(|a, b| {
                let [a, b] = [a, b].map(|p| p.distance_squared(pos));
                a.total_cmp(&b)
            });
            if alert && !hunting {
                // `PolymorphicAI.FullyAlert`.
                ex.brute.on = true;
                ex.brute.halt(0.42);
                ex.brute.look_at = target.map(|p| p.x);
            }
            let chance = (mook.frame as f32 * 37.0 + pos.x * 0.7).sin() * 0.5 + 0.5;
            dir = ex.brute.think(&grid, &mut mook, pos, prey, chance, dt);
            if ex.brute.hurts() {
                let size = MookKind::Regular.unit_size();
                (touches_hero, touches_rider) =
                    meets(&|at| brute_strikes(pos, mook.facing, at, size));
            }
        } else if panicking || burning {
            if let Some(ex) = extra.as_deref_mut() {
                if ex.panic_dir == 0.0 {
                    ex.panic_dir = if mook.facing != 0.0 { mook.facing } else { 1.0 };
                }
                dir = ex.panic_dir;
                mook.facing = dir.signum();
            }
        } else if let Some(tpos) = attracted_turkey {
            if let Some(ex) = extra.as_deref_mut()
                && !ex.attracted
                && lure.is_none()
            {
                ex.attracted = true;
                emit_sfx(&mut sfx, kind.voice(Sfx::MookAlert));
                emit_vfx(
                    &mut vfx,
                    VfxEvent::AlertBubble {
                        pos: pos + Vec2::new(0.0, 28.0),
                    },
                );
            }
            let tdx = tpos.x - pos.x;
            if tdx.abs() > 2.0 {
                mook.facing = tdx.signum();
            }
            if tdx.abs() > if lure.is_some() { 1.0 } else { 10.0 } {
                dir = mook.facing;
            }
        } else if alert {
            if let Some(ex) = extra.as_deref_mut() {
                ex.attracted = false;
                if ex.melee_cooldown > 0.0 {
                    ex.melee_cooldown = (ex.melee_cooldown - dt).max(0.0);
                }
            }
            // A skinless mook runs one column past the hero, or up to a wall.
            let charges = kind == MookKind::Skinless && mook.vel.x != 0.0;
            if dx.abs() > if charges { TILE } else { 2.0 } {
                mook.facing = dx.signum();
            }
            if kind.is_melee_charger() {
                // `MookDog`, `AlienFaceHugger`, `AlienXenomorph`: aggressive melee
                // stalkers/chargers that pounce toward the hero.
                if dx.abs() > 8.0 {
                    dir = mook.facing;
                }
                let dy_abs = target.map(|t| (t.y - pos.y).abs()).unwrap_or(999.0);
                // [`crate::face_hugger::leap_face_huggers`].
                let bites = kind != MookKind::AlienFaceHugger;
                let ready = bites && extra.as_deref().is_none_or(|e| e.melee_cooldown <= 0.0);
                if ready && mook.grounded && dx.abs() <= 46.0 && dy_abs <= 30.0 {
                    emit_vfx(
                        &mut vfx,
                        puff_dust(DustKind::Jump, pos, mook.vel.x, mook.facing, false),
                    );
                    let lift = if kind == MookKind::MegaDog { 1.15 } else { 1.0 };
                    mook.vel = Vec2::new(mook.facing * 175.0, 155.0 * lift);
                    mook.grounded = false;
                    if let Some(ex) = extra.as_deref_mut() {
                        ex.melee_cooldown = 0.75;
                    }
                    emit_sfx(&mut sfx, kind.leap_cry());
                }
                (touches_hero, touches_rider) =
                    meets(&|at| bites && (at - pos).abs().cmple(Vec2::new(15.0, 24.0)).all());
            } else if kind == MookKind::BigGuy {
                // `MookBigGuy`: slow heavy advance.
                if dx.abs() > 96.0 {
                    dir = mook.facing;
                }
            } else if kind == MookKind::Skinless {
                // `SkinlessMookAI.DoAlertedThink`: never stands still.
                dir = mook.facing;
            } else if kind.is_hoverer() {
                // `MookJetpack` / `AlienMosquito`: hovers above ground tracking horizontally.
                if dx.abs() > 72.0 {
                    dir = mook.facing;
                }
            } else if dx.abs() > 64.0 {
                dir = mook.facing;
            }
        } else if let Some(guard) = guard {
            mook.facing = guard.side;
        } else if let Some(led_by) = led_by {
            dir = led_by.side();
            keys = Some(led_by);
        } else {
            if let Some(ex) = extra.as_deref_mut() {
                ex.attracted = false;
                if ex.melee_cooldown > 0.0 {
                    ex.melee_cooldown = (ex.melee_cooldown - dt).max(0.0);
                }
            }
            at_rest = true;
            dir = idle.step(dt, time.elapsed_secs(), &grid, kind, pos, &mut mook.facing);
        }

        if !at_rest {
            idle.forget();
        }

        if touches_hero && !piloted_tank {
            if hero_metal && kind.is_dog() {
                // `Brominator.Damage`: the bite scares the dog itself.
                if let Some(ex) = extra.as_deref_mut() {
                    ex.panic = 2.0;
                    ex.panic_dir = -mook.facing;
                }
                emit_sfx(&mut sfx, kind.voice(Sfx::MookPanic));
            } else if hero_deflecting {
                mook.stun = mook.stun.max(0.6);
                mook.vel = Vec2::new(-mook.facing * 110.0, 120.0);
                mook.grounded = false;
                emit_sfx(&mut sfx, Sfx::Melee);
            } else if !hero_invuln {
                hero_melee_hit = true;
                emit_sfx(&mut sfx, Sfx::Melee);
            }
        }

        if touches_rider {
            rider_melee_hit = Some(mook.vel);
            emit_sfx(&mut sfx, Sfx::Melee);
        }

        if detonate_suicide {
            mook.alive = false;
            if let Some(para) = extra.as_deref_mut().and_then(|e| e.parachute.take()) {
                commands.entity(para).try_despawn();
            }
            commands.entity(entity).try_despawn();
            commands.entity(mook.gun).try_despawn();
            trigger_suicide_detonation(
                &mut commands,
                who,
                pos,
                &mut booms,
                &mut enemy_booms,
                &mut sfx,
                &mut vfx,
            );
            continue;
        }

        // Ledge & ladder-shaft edge check BEFORE horizontal acceleration
        // (`PolymorphicAI.SetupAvailableGridPoints` + `MookSuicide.GetGroundHeightGround`):
        // - Charging `MookSuicide`, panicking, burning, and turkey-attracted Mooks
        //   run straight off cliffs and ladder shafts!
        // - Alerted gun Mooks halt cleanly at the edge and shoot (no creeping).
        // - Calmly patrolling Mooks stop at the edge.
        // - A hunting brute walks and charges on over any edge.
        // - Whoever has a way to go jumps, climbs, and drops as it demands.
        let ignore_ledges = charging_suicide
            || panicking
            || burning
            || attracted_turkey.is_some()
            || hunting
            || keys.is_some();
        if !ignore_ledges && dir != 0.0 && mook.grounded {
            let lead_x = pos.x + dir * (MOOK_HALF.x + 2.0);
            let lead_col = ((lead_x + TILE * 0.5) / TILE).floor() as i32;
            let below_row = ((pos.y - 0.5 + TILE * 0.5) / TILE).floor() as i32;
            if !grid.is_solid(lead_col, below_row) {
                if alert {
                    dir = 0.0;
                    mook.vel.x = 0.0;
                } else {
                    idle.give_up();
                    dir = 0.0;
                    mook.vel.x = 0.0;
                }
            }
        }

        // `MookHellBoomer.AddSpeedLeft`.
        let lifts_weight = kind.is_boomer() && matches!(mook.frame.rem_euclid(8), 5 | 6);
        // `SkinnedMook.GetFootPoofColor`.
        let bloody = kind == MookKind::Skinless;
        let (moved, landed_with) = if let (Some(led), Some(keys)) = (led.as_deref_mut(), &keys) {
            led.walk(&grid, &mut mook, pos, keys, dt)
        } else {
            if let Some(led) = led.as_deref_mut() {
                led.let_go();
            }
            // Gravity (gentle -48 px/s while parachuting; hover thrust for Jetpack / Mosquito).
            if kind.is_hoverer() && !stunned && !burning {
                let target_y = extra
                    .as_deref()
                    .map(|e| e.jetpack_y)
                    .filter(|&y| y > 0.0)
                    .unwrap_or(pos.y + 40.0);
                let bob = (time.elapsed_secs() * 4.0 + pos.x * 0.05).sin() * 6.0;
                mook.vel.y = ((target_y + bob - pos.y) * 5.0).clamp(-90.0, 110.0);
                if kind == MookKind::Jetpack
                    && let Some(ex) = extra.as_deref_mut()
                {
                    ex.jetpack_vfx -= dt;
                    if ex.jetpack_vfx <= 0.0 {
                        ex.jetpack_vfx = 0.09;
                        emit_vfx(
                            &mut vfx,
                            VfxEvent::FlamePuff {
                                pos: pos + Vec2::new(-mook.facing * 4.0, 4.0),
                            },
                        );
                    }
                }
            } else if on_chute {
                mook.vel.y = (mook.vel.y - MOOK_GRAVITY * 0.25 * dt).max(-48.0);
            } else {
                mook.vel.y = (mook.vel.y - MOOK_GRAVITY * dt).max(MOOK_MAX_FALL);
            }
            let (calm, alerted, scared) = kind.run_speeds();
            let mut speed = if kind == MookKind::Scout
                && let Some(led) = led.as_deref()
            {
                led.gait.speed
            } else if panicking || burning {
                scared
            } else if alert || charging_suicide {
                alerted
            } else {
                calm
            };
            if on_chute {
                // `Mook.AddSpeedLeft`.
                speed *= 0.4;
            }
            if lifts_weight {
                speed *= 0.3;
            }
            mook.vel.x = if kind == MookKind::AlienBrute
                && let Some(ex) = extra.as_deref_mut()
            {
                ex.brute.pace(&mook, dir, speed, dt)
            } else if !mook.grounded || mook.vel.x.abs() > speed && !kind.is_boomer() {
                // In the air, in a pounce, or thrown by a blast.
                let target_vx = dir * speed;
                let accel = 260.0 * dt;
                if mook.vel.x < target_vx {
                    (mook.vel.x + accel).min(target_vx)
                } else {
                    (mook.vel.x - accel).max(target_vx)
                }
            } else if dir == 0.0 {
                ground_friction(mook.vel.x, dt)
            } else {
                stride(mook.vel.x, dir, speed, dt)
            };
            let mut delta = mook.vel * dt;
            if let Some(ex) = extra.as_deref_mut() {
                ex.blast_x *= (1.0 - 4.0 * dt).max(0.0);
                delta.x += ex.blast_x * dt;
            }
            let mut held = false;
            if let Some(half_width) = kind.half_width().filter(|_| delta.x != 0.0) {
                // `ConstrainToWalls`: the rays at `waistHeight` and below the head.
                let side = delta.x.signum();
                let reach = half_width + delta.x.abs();
                for height in [10.0, 20.0] {
                    let from = pos + Vec2::new(0.0, height);
                    if let Some((col, _)) = wall_ahead(&grid, from, side, reach) {
                        let face = col as f32 * TILE - side * TILE * 0.5;
                        let free = (face - pos.x) * side - half_width;
                        delta.x = side * free.clamp(0.0, delta.x.abs());
                        held = true;
                    }
                }
            }
            if at_rest && delta.x != 0.0 {
                // `Mook.ConstrainToFragileBarriers`: whoever is not calm runs
                // [`crate::doors::run_doors`] open.
                let side = delta.x.signum();
                let half_width = kind.half_width().unwrap_or(HALF_WIDTH);
                let ahead = |x: f32| pos + Vec2::new(x * side, 10.0);
                let reach = half_width + delta.x.abs();
                if let Some(gap) = door_on_way(&grid, ahead(-2.0), ahead(reach)) {
                    delta.x = side * (gap - 2.0 - half_width).clamp(0.0, delta.x.abs());
                    held = true;
                }
            }
            let (moved, hit_x, hit_y) = move_and_collide(&grid, pos, kind.half(), delta);
            let hit_x = hit_x || held;
            let landed_with = (hit_y && !mook.grounded).then_some(-mook.vel.y);
            if hit_x {
                mook.vel.x = 0.0;
                if charging_suicide && !panicking {
                    // `SuicideAI.cs:148`: wall-blocked bomber burns fuse 3.5x faster
                    // and detonates against the wall instead of pacing away.
                    if let Some(ex) = extra.as_deref_mut() {
                        ex.suicide_timer -= dt * 2.5;
                    }
                } else {
                    idle.give_up();
                    if let Some(ex) = extra.as_deref_mut() {
                        ex.panic_dir = -ex.panic_dir;
                    }
                }
            }
            if hit_y {
                if mook.vel.y < 0.0 {
                    mook.grounded = true;
                    mook.vel.y = 0.0;
                } else {
                    mook.vel.y = 0.0;
                }
            } else {
                mook.grounded = false;
            }
            if is_ball
                && let Some(fall_speed) = landed_with
                && fall_speed > melter::BOUNCES_ABOVE
            {
                // `AlienMelter.Land`.
                mook.vel.y = fall_speed * melter::BOUNCE;
                mook.grounded = false;
                emit_sfx(&mut sfx, Sfx::MelterThump);
            }
            (moved, landed_with)
        };
        let climbs = led.as_deref().is_some_and(Led::climbs);

        // Fall damage (`Mook.FallDamage`).
        let mut died_from_fall = false;
        if let Some(ex) = extra.as_deref_mut() {
            if ex.was_grounded && !mook.grounded {
                ex.fall_start_y = pos.y;
            } else if !on_chute
                && !ex.was_grounded
                && mook.grounded
                && ex.fall_start_y - moved.y >= kind.deadly_fall()
            {
                died_from_fall = true;
            }
            ex.was_grounded = mook.grounded;
            if climbs {
                ex.fall_start_y = moved.y;
            }
        }
        // `MookSuicideUndead.Land` after the start of his charge.
        let ends_charge =
            kind == MookKind::UndeadBomber && charging_suicide && landed_with.is_some();
        if died_from_fall || ends_charge {
            mook.alive = false;
            if let Some(para) = extra.as_deref_mut().and_then(|e| e.parachute.take()) {
                commands.entity(para).try_despawn();
            }
            commands.entity(entity).try_despawn();
            commands.entity(mook.gun).try_despawn();
            if kind == MookKind::Suicide || ends_charge {
                trigger_suicide_detonation(
                    &mut commands,
                    who,
                    moved,
                    &mut booms,
                    &mut enemy_booms,
                    &mut sfx,
                    &mut vfx,
                );
            } else {
                let hp = extra.as_deref().map_or(1, |ex| ex.hp);
                let (left, vel) = if kind.is_heavy() {
                    // `FallDamage` of `MookHellBoomer`, `MookBigGuy`, and
                    // `MookHellBigGuy`.
                    let damage = if kind == MookKind::HellBigGuy { 41 } else { 30 };
                    (hp - damage, Vec2::new(0.0, 450.0))
                } else {
                    // `Mook.FallDamage`. `Death` does not touch the speed.
                    let slide = Vec2::new(mook.vel.x, 0.0);
                    (hp - 5, slide + gore::thrown_by(Vec2::ZERO))
                };
                spawn_mook_corpse(
                    &mut commands,
                    Some(&sprites),
                    moved + Vec2::new(0.0, kind.frame_dims().2),
                    vel,
                    mook.facing,
                    who,
                    Some(left),
                );
                gore::bleed(&mut vfx, kind, moved, vel);
                emit_sfx(&mut sfx, kind.voice(Sfx::MookDeath));
            }
            continue;
        }

        pos = moved;
        if pos.y < -TILE * 3.0 {
            mook.alive = false;
            if let Some(para) = extra.as_deref_mut().and_then(|e| e.parachute.take()) {
                commands.entity(para).try_despawn();
            }
            commands.entity(entity).try_despawn();
            commands.entity(mook.gun).try_despawn();
            continue;
        }
        // `TestVanDammeAnim.Land`.
        if let Some(fall_speed) = landed_with
            && fall_speed > LAND_DUST_MIN_FALL
        {
            emit_vfx(
                &mut vfx,
                puff_dust(DustKind::Land, moved, mook.vel.x, mook.facing, bloody),
            );
            if dir != 0.0 {
                emit_vfx(&mut vfx, foot_dust(moved + Vec2::Y, Vec2::Y, false));
            }
        }
        if kind == MookKind::AlienBrute
            && let Some(ex) = extra.as_deref_mut()
        {
            let brute = &mut ex.brute;
            if let Some(fall_speed) = landed_with {
                // `AlienBrute.Land`.
                if fall_speed > 210.0 {
                    brute.halt(0.6);
                    brute.crouch = 6;
                    brute.slam = fall_speed > 260.0;
                    mook.vel.x = 0.0;
                    mook.frame_counter = 0.0;
                    dir = 0.0;
                }
                brute.shake = match fall_speed {
                    ..=60.0 => 0.0,
                    ..=210.0 => 0.3,
                    ..=260.0 => 0.5,
                    _ => 0.8,
                };
            }
            brute.skid_dust -= dt;
            if brute.skidding && mook.grounded && brute.skid_dust < 0.0 {
                brute.skid_dust = 0.03;
                brute.shake = brute.shake.max(0.05);
                for x in [12.0, -8.0] {
                    let at = pos + Vec2::new(x * mook.facing, 2.0);
                    emit_vfx(&mut vfx, foot_dust(at, mook.vel, false));
                }
            }
        }
        let (frame_w, frame_h, offset_y) = kind.frame_dims();
        tf.translation.x = pos.x;
        tf.translation.y = pos.y + offset_y;
        sprite.flip_x = mook.facing < 0.0;

        // Animation: idle col 0 / row 0, run row, airborne flailing row 2 when
        // falling, and raised hands in a panic, also under a parachute
        // (`Mook.AnimateJumping`).
        let moving = mook.vel.x.abs() > 5.0;
        let (run_rate, run_frames, run_row, frames_per_puff) = kind.run_cycle();
        let raised_hands = if is_ball {
            None
        } else if who.headless {
            Some(kind.panic_cycle(false))
        } else if !(on_chute || moving && mook.grounded) {
            None
        } else if charging_suicide && !burning {
            // `MookSuicide.AnimateRunning` of an alerted bomber.
            let frames = if kind == MookKind::Suicide { 8 } else { 4 };
            Some((0.0334, 21, frames, 0))
        } else if hunting {
            // `willPanicWhenOnFire` of the brute is off.
            None
        } else {
            // `ScoutMook.AnimateRunning`.
            let waves = led.as_deref().is_some_and(|led| led.waves);
            (panicking || burning || waves).then(|| kind.panic_cycle(burning))
        };
        let airborne = !mook.grounded && !on_chute && !climbs;
        let rate = if is_ball {
            melter::FRAME_TIME
        } else if let Some((rate, ..)) = raised_hands {
            rate
        } else if dancing {
            0.066
        } else if kind == MookKind::AlienBrute
            && let Some(ex) = extra.as_deref()
        {
            ex.brute.pose(&mook, dir != 0.0).0
        } else if moving && !airborne {
            run_rate * if lifts_weight { 1.65 } else { 1.0 }
        } else {
            0.0667
        };
        mook.frame_counter += dt;
        let mut frame_changed = false;
        while mook.frame_counter > rate {
            mook.frame_counter -= rate;
            mook.frame += 1;
            frame_changed = true;
        }
        if kind == MookKind::AlienBrute
            && let Some(ex) = extra.as_deref_mut()
        {
            let brute = &mut ex.brute;
            if mook.grounded {
                brute.air_frames = [0, 0];
            } else if frame_changed {
                brute.air_frames[usize::from(mook.vel.y <= 50.0)] += 1;
            }
            if frame_changed {
                brute.crouch = (brute.crouch - 1).max(0);
                let steps = mook.grounded && dir != 0.0;
                let heavy = if brute.charge > 0.0 {
                    matches!(mook.frame % 7, 1 | 2 | 4 | 6)
                } else {
                    mook.frame % 10 == 0
                };
                if steps && heavy {
                    brute.shake = brute.shake.max(0.1);
                }
            }
        }
        // The panicking, burning, and charging frames raise no dust
        // (`Mook.AnimateRunning`, `MookSuicide.AnimateRunning`).
        if frame_changed
            && mook.frame % frames_per_puff == 0
            && moving
            && mook.grounded
            && kind.kicks_dust()
            && !(panicking || burning || charging_suicide)
        {
            emit_vfx(&mut vfx, run_dust(pos, mook.facing, bloody));
        }
        if is_ball
            && frame_changed
            && mook.frame % melter::FRAMES_PER_SOUND == 0
            && mook.grounded
            && mook.vel.x.abs() > 60.0
        {
            emit_sfx(&mut sfx, Sfx::MelterRoll);
        }
        let (body_col, body_row) = if is_ball {
            melter::ball_cell(mook.frame)
        } else if let Some((_, first, frames, row)) = raised_hands {
            ((first + mook.frame.max(0) % frames) as usize, row)
        } else if dancing {
            // `AnimateDancingFrames`.
            let (first, row) = kind.dance_cell();
            ((first + mook.frame.max(0) % 12) as usize, row)
        } else if kind.is_dog() && !airborne {
            // `MookDog`: row 1 unaware run (`cols 0..7`), row 3 alerted charge (`cols 0..7`).
            if !mook.grounded {
                (2, 3)
            } else if moving {
                let row = if alert { 3 } else { 1 };
                ((mook.frame.max(0) % 8) as usize, row)
            } else {
                (0, 0)
            }
        } else if kind == MookKind::AlienBrute
            && let Some(ex) = extra.as_deref()
        {
            ex.brute.pose(&mook, dir != 0.0).1
        } else if climbs && let Some(led) = led.as_deref() {
            led.climbing_cell(pos)
        } else if airborne {
            kind.jump_cell(mook.vel, mook.frame)
        } else if moving && mook.grounded {
            ((mook.frame.max(0) % run_frames) as usize, run_row)
        } else {
            (0, 0)
        };
        // Detach parachute canopy once the Mook touches solid ground.
        if let Some(ex) = extra.as_deref_mut()
            && let Some(para) = ex.parachute
        {
            if mook.grounded {
                commands.entity(para).try_despawn();
                ex.parachute = None;
                ex.fall_start_y = moved.y;
            } else if let Ok((_, _, mut ptf)) = para_q.get_mut(para) {
                ptf.translation.x = moved.x;
                ptf.translation.y = moved.y + MOOK_CANOPY;
            }
        }

        sprite.rect = Some(Rect::new(
            body_col as f32 * frame_w,
            body_row as f32 * frame_h,
            (body_col + 1) as f32 * frame_w,
            (body_row + 1) as f32 * frame_h,
        ));

        // `RunGun`.
        if mook.gun_frame > 0 {
            mook.fire_anim += dt;
            if mook.fire_anim > 0.0334 {
                mook.fire_anim -= 0.0334;
                mook.gun_frame -= 1;
            }
        }

        // Shooting when the player is in sight
        // (Suicide Mooks & melee chargers lunge instead of shooting; disarmed RiotShields panic).
        let aims = alert
            && !kind.is_bomber()
            && !kind.is_melee_charger()
            && (kind != MookKind::RiotShield || extra.as_deref().is_none_or(|e| e.has_shield))
            && !stunned
            && !dancing
            && !panicking
            && !burning;
        // The rest of a burst at nobody.
        let has_burst = kind == MookKind::BigGuy
            && !stunned
            && (extra.as_deref()).is_some_and(|ex| ex.guard.is_some() && ex.big_burst_left > 0);
        if fires_blindly {
            mook.fire_timer = 0.0;
        }
        if (aims || fires_blindly || has_burst) && kind.shoots() {
            let hard = clock.settings.as_deref().is_some_and(|s| s.mode.is_hard());
            mook.fire_timer -= dt;
            if mook.fire_timer <= 0.0 {
                if kind == MookKind::BigGuy {
                    // `MookBigGuy`: rapid `0.07 s` minigun stream (`400 px/s`,
                    // `ySpeed = random(-15..+30)`, brass shell ejection) in 6-round bursts!
                    let burst_rem = if let Some(ex) = extra.as_deref_mut() {
                        if ex.big_burst_left == 0 {
                            ex.big_burst_left = 6;
                        }
                        ex.big_burst_left = ex.big_burst_left.saturating_sub(1);
                        ex.big_burst_left
                    } else {
                        0
                    };
                    mook.fire_timer = if burst_rem > 0 {
                        0.07
                    } else if hard {
                        0.50
                    } else {
                        0.72
                    };
                    mook.gun_frame = 3;
                    let muzzle = pos + Vec2::new(mook.facing * 17.0, 9.0);
                    let spread_y = ((mook.frame as f32 * 37.0 + pos.x * 0.7).sin() * 22.5) + 7.5;
                    let speed = if hard { 460.0 } else { 400.0 };
                    commands.spawn((
                        EnemyBullet {
                            vel: Vec2::new(mook.facing * speed, spread_y),
                            life: ENEMY_BULLET_LIFE,
                        },
                        Sprite {
                            image: sprites.bullet.clone(),
                            rect: Some(Rect::new(0.0, 0.0, 16.0, 16.0)),
                            custom_size: Some(Vec2::splat(13.0)),
                            color: Color::srgb(1.0, 0.72, 0.30),
                            flip_x: mook.facing < 0.0,
                            ..default()
                        },
                        Transform::from_xyz(muzzle.x, muzzle.y, Z_ENEMY_BULLET),
                    ));
                    emit_sfx(&mut sfx, Sfx::Rifle);
                    emit_vfx(
                        &mut vfx,
                        VfxEvent::MuzzleFlash {
                            pos: muzzle,
                            facing: mook.facing,
                        },
                    );
                    emit_vfx(
                        &mut vfx,
                        VfxEvent::ShellCasing {
                            pos: muzzle - Vec2::new(mook.facing * 6.0, 0.0),
                            facing: mook.facing,
                        },
                    );
                } else if kind == MookKind::Grenadier {
                    // `MookGrenadier`: lobs arcing grenade!
                    mook.fire_timer = if hard { 1.1 } else { 1.5 };
                    let throw_vx = (dx.clamp(-160.0, 160.0) * 1.15).clamp(-190.0, 190.0);
                    let muzzle = pos + Vec2::new(mook.facing * 8.0, 14.0);
                    commands.spawn((
                        crate::enemies::EnemyBomb {
                            vel: Vec2::new(
                                if throw_vx.abs() < 40.0 {
                                    mook.facing * 85.0
                                } else {
                                    throw_vx
                                },
                                185.0,
                            ),
                            life: 2.2,
                        },
                        Sprite {
                            image: sprites.bullet.clone(),
                            rect: Some(Rect::new(0.0, 0.0, 16.0, 16.0)),
                            custom_size: Some(Vec2::splat(12.0)),
                            color: Color::srgb(0.45, 0.85, 0.25),
                            ..default()
                        },
                        Transform::from_xyz(muzzle.x, muzzle.y, Z_ENEMY_BULLET),
                    ));
                    emit_sfx(&mut sfx, Sfx::BroThrow);
                } else if kind == MookKind::Bazooka {
                    // `MookBazooka`: fires `100 px/s` RPG rocket (`fireDelay = 1.4 s`, `-40` recoil).
                    mook.fire_timer = if hard { 1.05 } else { 1.4 };
                    mook.gun_frame = 3;
                    mook.vel.x -= mook.facing * 40.0;
                    let muzzle = pos + Vec2::new(mook.facing * 12.0, 8.0);
                    let vel = Vec2::new(mook.facing * 100.0, 0.0);
                    let wobble = crate::hanging::chance(time.elapsed_secs() + muzzle.x);
                    crate::enemies::EnemyRocket::seeking(vel, wobble).launch(
                        &mut commands,
                        sprites.enemy_rocket.clone(),
                        muzzle.extend(Z_ENEMY_BULLET + 0.1),
                    );
                    emit_sfx(&mut sfx, Sfx::Rocket);
                    emit_vfx(
                        &mut vfx,
                        VfxEvent::MuzzleFlash {
                            pos: muzzle,
                            facing: mook.facing,
                        },
                    );
                } else {
                    mook.fire_timer = if hard { 0.63 } else { 0.9 };
                    mook.gun_frame = 3;
                    let muzzle = pos + Vec2::new(mook.facing * 10.0, 10.0);
                    let bullet_speed = if hard {
                        ENEMY_BULLET_SPEED * 1.25
                    } else {
                        ENEMY_BULLET_SPEED
                    };
                    commands.spawn((
                        EnemyBullet {
                            vel: Vec2::new(mook.facing * bullet_speed, 0.0),
                            life: ENEMY_BULLET_LIFE,
                        },
                        Sprite {
                            image: sprites.bullet.clone(),
                            rect: Some(Rect::new(0.0, 0.0, 16.0, 16.0)),
                            custom_size: Some(Vec2::splat(12.0)),
                            color: Color::srgb(1.0, 0.55, 0.45),
                            flip_x: mook.facing < 0.0,
                            ..default()
                        },
                        Transform::from_xyz(muzzle.x, muzzle.y, Z_ENEMY_BULLET),
                    ));
                    emit_sfx(&mut sfx, Sfx::Rifle);
                    emit_vfx(
                        &mut vfx,
                        VfxEvent::MuzzleFlash {
                            pos: muzzle,
                            facing: mook.facing,
                        },
                    );
                }
            }
        } else {
            mook.fire_timer = mook.fire_timer.max(0.35);
        }
        // `MookDog.PlayGreetingSound`.
        let has_greeted = guard.is_some_and(|guard| guard.has_greeted());
        let greets = aims || has_greeted || alert && kind.is_dog();
        let was_aiming = extra
            .as_deref_mut()
            .is_none_or(|ex| std::mem::replace(&mut ex.aiming, greets));
        if greets && !was_aiming && !kind.is_alien() {
            emit_sfx(&mut sfx, kind.voice(Sfx::MookAlert));
            emit_vfx(
                &mut vfx,
                VfxEvent::AlertBubble {
                    pos: pos + Vec2::new(0.0, 28.0),
                },
            );
        }
        if let Ok((mut gun_tf, mut gun_sprite, mut gun_vis)) = gun_q.get_mut(mook.gun) {
            let (gun_w, gun_x) = kind.gun_dims();
            let lift = match mook.vel.y {
                _ if !airborne => 0.0,
                y if y > 20.0 => 0.0,
                y if y < -55.0 => 2.0,
                _ => 1.0,
            };
            gun_tf.translation.x = pos.x + mook.facing * gun_x;
            gun_tf.translation.y = pos.y + SPRITE_OFFSET_Y + lift;
            gun_sprite.flip_x = mook.facing < 0.0;
            let running = moving && mook.grounded;
            // `DeactivateGun`: the arms of these frames are in the body sheet.
            let hidden = !kind.has_gun_sprite()
                || raised_hands.is_some()
                || dancing
                || kind == MookKind::RiotShield && extra.as_deref().is_some_and(|e| !e.has_shield)
                || kind == MookKind::Skinless && alert && running;
            *gun_vis = if hidden {
                Visibility::Hidden
            } else {
                Visibility::Inherited
            };
            // `MookTrooper.SetGunSprite`.
            let lowering = match extra.as_deref_mut() {
                Some(ex) if kind.carries_gun_upright() => {
                    if mook.gun_frame > 0 {
                        ex.gun_lowering = 7;
                    } else if !(alert || has_greeted || stunned) {
                        ex.gun_lowering = 0;
                    } else if (alert || has_greeted) && frame_changed {
                        ex.gun_lowering = (ex.gun_lowering + 1).min(7);
                    }
                    ex.gun_lowering
                }
                _ => 7,
            };
            let run_col = if running { mook.frame.max(0) % 8 } else { 0 };
            let (gun_col, gun_row) = if kind == MookKind::RiotShield {
                (0, 0)
            } else if mook.gun_frame > 0 {
                (mook.gun_frame, 0)
            } else {
                match lowering {
                    0 => (run_col, 2),
                    1..=6 => (lowering, 3),
                    _ => (run_col, i32::from(running)),
                }
            };
            let corner = Vec2::new(gun_col as f32 * gun_w, gun_row as f32 * 32.0);
            gun_sprite.rect = Some(Rect::from_corners(corner, corner + Vec2::new(gun_w, 32.0)));
        }
    }

    if let Some(force) = rider_melee_hit
        && let Ok((mut back, _)) = riders.single_mut()
    {
        back.kill(force);
    }
    if hero_melee_hit
        && let Ok((_, intro, Some(mut life))) = player_q.single_mut()
        && !intro.is_some_and(|i| i.pending)
        && !life.dead
        && life.invuln <= 0.0
    {
        life.dead = true;
        life.timer = 1.8;
        life.hit_applied = false;
    }

    // `Parachute.Update`: never allow an orphaned canopy to hang in midair after
    // its owning Mook has landed, exploded, been crushed, or despawned.
    for (para_e, para, _) in &para_q {
        let attached = mook_q
            .get(para.owner)
            .is_ok_and(|(_, m, ex, ..)| m.alive && ex.is_some_and(|e| e.parachute == Some(para_e)));
        if !attached {
            commands.entity(para_e).try_despawn();
        }
    }
}

/// Lets an enemy who does not walk fall to the ground.
pub(crate) fn settle(
    grid: &TerrainGrid,
    mook: &mut Mook,
    tf: &mut Transform,
    offset_y: f32,
    dt: f32,
) {
    let feet = feet_of(tf, offset_y);
    let fall = (mook.vel.y - MOOK_GRAVITY * dt).max(MOOK_MAX_FALL);
    mook.vel = Vec2::new(0.0, fall);
    let (moved, _, landed) = move_and_collide(grid, feet, MOOK_HALF, mook.vel * dt);
    mook.grounded = landed;
    if landed {
        mook.vel.y = 0.0;
    }
    tf.translation.y = moved.y + offset_y;
}

/// `Map.HitLivingUnits`: whether a unit with these feet and this size is within
/// `reach` of a point.
pub(crate) fn unit_in_reach(point: Vec2, reach: Vec2, feet: Vec2, size: Vec2) -> bool {
    let gap = feet + Vec2::new(0.0, size.y * 0.5 + 3.0) - point;
    (gap.abs() - reach).cmplt(size).all()
}

/// The blow of a charging brute: 7 px around a point in front of him.
fn brute_strikes(brute_feet: Vec2, side: f32, feet: Vec2, size: Vec2) -> bool {
    let point = brute_feet + Vec2::new(16.0 * side, 6.0);
    unit_in_reach(point, Vec2::splat(7.0), feet, size)
}

/// Damage of one enemy to another. A dead one flies off with `force`. Returns
/// his body.
#[allow(clippy::too_many_arguments)]
pub(crate) fn batter_mook(
    commands: &mut Commands,
    fb: &mut crate::player::PlayerFeedback,
    enemy_booms: &mut Option<ResMut<Messages<crate::player::EnemyExplosion>>>,
    sprites: Option<&DoodadSprites>,
    (victim, mook, ex, tf): (Entity, &mut Mook, &mut MookExtra, &Transform),
    damage: i32,
    force: Vec2,
) -> Option<Entity> {
    let pos = tf.translation.truncate();
    ex.hp -= damage;
    let dies = ex.hp <= 0;
    emit_sfx(&mut fb.sfx, Sfx::GibSplat);
    if !dies {
        return None;
    }
    let feet = feet_of(tf, ex.kind.frame_dims().2);
    let who = Victim::of(Some(ex));
    gore::bleed(&mut fb.vfx, ex.kind, feet, force);
    mook.alive = false;
    if let Some(para) = ex.parachute.take() {
        commands.entity(para).try_despawn();
    }
    commands.entity(victim).try_despawn();
    commands.entity(mook.gun).try_despawn();
    if ex.kind == MookKind::Suicide || who.headless && ex.kind == MookKind::Jetpack {
        trigger_suicide_detonation(
            commands,
            who,
            feet,
            &mut fb.booms,
            enemy_booms,
            &mut fb.sfx,
            &mut fb.vfx,
        );
        None
    } else {
        emit_sfx(&mut fb.sfx, ex.kind.voice(Sfx::MookDeath));
        spawn_mook_corpse(commands, sprites, pos, force, mook.facing, who, Some(ex.hp))
    }
}

/// What an `AlienBrute` runs into (`AlienBrute.Update` and `RunFiring`): the
/// wall in front of him breaks, a steel one throws him back, and an enemy in
/// his way takes 20 damage. [`update_mooks`] sees to the hero.
pub fn update_brute_charges(
    mut commands: Commands,
    mut grid: ResMut<TerrainGrid>,
    mut fb: crate::player::PlayerFeedback,
    mut enemy_booms: Option<ResMut<Messages<crate::player::EnemyExplosion>>>,
    sprites: Option<Res<DoodadSprites>>,
    camera: Query<&Transform, (With<ParallaxCamera>, Without<Mook>)>,
    mut mooks: Query<(Entity, &mut Mook, &mut MookExtra, &Transform)>,
) {
    if fb.cutscene.as_deref().is_some_and(|c| c.active)
        || fb.fail.as_deref().is_some_and(|f| f.active)
        || fb.hitstop.as_deref().is_some_and(|h| h.active())
    {
        return;
    }
    let mut charges = vec![];
    for (entity, mut mook, mut ex, tf) in &mut mooks {
        if !mook.alive || ex.kind != MookKind::AlienBrute {
            continue;
        }
        let feet = feet_of(tf, ex.kind.frame_dims().2);
        let mut blows = vec![];
        if std::mem::take(&mut ex.brute.slam) {
            // `DamageGroundBelow`: 8 px around two points 11 px to the sides.
            blows.extend([-17.0, -5.0, 5.0, 17.0].map(|x| {
                let under = ((feet + Vec2::new(x, -1.0)) / TILE).round();
                (under.x as i32, under.y as i32, 10)
            }));
        }
        if ex.brute.charge > 0.0 && mook.grounded {
            let walls = [10.0, 23.0].map(|height| {
                let from = feet + Vec2::new(0.0, height);
                wall_ahead(&grid, from, mook.facing, BRUTE_HALF_WIDTH + 1.0)
            });
            let mut walls = walls.into_iter().flatten().peekable();
            if walls.peek().is_some() {
                ex.brute.shake = 0.5;
            }
            for (col, row) in walls {
                blows.push((col, row, 15));
                if grid.raw(col, row) == STEEL {
                    daze_brute(&mut mook, &mut ex.brute);
                }
            }
        }
        for (col, row, damage) in blows {
            crate::player::bros::damage_single_cell(
                &mut grid,
                &mut fb,
                col as usize,
                row as usize,
                Vec2::new(col as f32, row as f32) * TILE,
                damage,
            );
        }
        if ex.brute.hurts() {
            charges.push((entity, feet, mook.facing));
        }
        let shake = std::mem::take(&mut ex.brute.shake);
        if let Some(sh) = fb.shake.as_deref_mut()
            && let Ok(camera) = camera.single()
        {
            // `SortOfFollow.Shake` moves the camera by up to 6 px times the
            // shake, and less for a distant source.
            let away = (feet - camera.translation.truncate()).abs() / Vec2::new(250.0, 160.0);
            let near = (Vec2::splat(2.0) - away).clamp(Vec2::ZERO, Vec2::ONE);
            sh.trauma = sh.trauma.max((shake * near.x * near.y * 0.8).sqrt());
        }
    }
    for (brute, from, side) in charges {
        let victim = mooks.iter().find(|(entity, mook, ex, tf)| {
            let feet = feet_of(tf, ex.kind.frame_dims().2);
            *entity != brute && mook.alive && brute_strikes(from, side, feet, ex.kind.unit_size())
        });
        let Some(victim) = victim.map(|(entity, ..)| entity) else {
            continue;
        };
        let Ok([(_, mut brute, mut hunt, _), (_, mut mook, mut ex, tf)]) =
            mooks.get_many_mut([brute, victim])
        else {
            continue;
        };
        if ex.kind == MookKind::AlienBrute {
            // `HeadCollision`.
            if mook.facing != side {
                daze_brute(&mut brute, &mut hunt.brute);
                daze_brute(&mut mook, &mut ex.brute);
            }
            continue;
        }
        batter_mook(
            &mut commands,
            &mut fb,
            &mut enemy_booms,
            sprites.as_deref(),
            (victim, &mut mook, &mut ex, tf),
            20,
            Vec2::new(side * BRUTE_CHARGE_SPEED, 120.0),
        );
    }
}

/// `Mook.FallOnFace`: how long he lies, and then the six steps to his feet.
const LYING_TIME: f32 = 1.0;
/// `Mook.fallDeathThreshold`.
const DEADLY_FALL_SPEED: f32 = 350.0;
const ENEMY_BULLET_DAMAGE: i32 = 1;
const FALLEN_FRAME_TIME: f32 = 0.045;
const SOMERSAULT_FRAME_TIME: f32 = 0.0225;

/// The time in which a bomber lies on his face before he explodes
/// (`MookSuicideUndead.RunFallen`), and the time up to his groan.
const BOMBER_LYING_TIME: f32 = 1.75;
const BOMBER_GROAN: f32 = 1.4;

/// An enemy whom the hero has thrown (`Mook.ThrowMook`), up to the moment when
/// he is back on his feet, or an undead bomber in the air. [`update_mooks`]
/// leaves him alone meanwhile.
#[derive(Component)]
pub struct ThrownMook {
    /// `backTumbling`: he spins, after a bounce or a throw high up.
    tumbles: bool,
    /// `tumbling` instead of a somersault: the leap of a bomber.
    rolls: bool,
    /// A common jump, off a motorbike (`ForceJumpOutOfBike`).
    leaps: bool,
    /// `frontSomersaulting`: a bomber out of the portal of a warlock.
    forwards: bool,
    /// Time in which he leaves the next one of his red traces, and their number.
    trace: (f32, u32),
    /// Time since he fell on his face.
    fallen: Option<f32>,
    /// `catchFriendlyBullets`: the bullets of the enemies hit him, too.
    catches_bullets: bool,
    /// The force of such a bullet.
    shot: Option<Vec2>,
}

impl ThrownMook {
    /// `Mook.ThrowMook`.
    pub fn new(vel: Vec2) -> Self {
        Self {
            tumbles: vel.y > 200.0,
            rolls: false,
            leaps: false,
            forwards: false,
            trace: (0.0, 0),
            fallen: None,
            catches_bullets: true,
            shot: None,
        }
    }

    /// `Mook.BackSomersault` of one whom another enemy knocks over.
    pub fn knocked() -> Self {
        Self {
            tumbles: true,
            catches_bullets: false,
            ..Self::new(Vec2::ZERO)
        }
    }

    /// `MookSuicideUndead.FrontSomersault`.
    pub fn flying_forwards() -> Self {
        Self {
            forwards: true,
            catches_bullets: false,
            ..Self::new(Vec2::ZERO)
        }
    }

    /// `Mook.Tumble`.
    pub fn rolling() -> Self {
        Self {
            rolls: true,
            catches_bullets: false,
            ..Self::new(Vec2::ZERO)
        }
    }

    /// `Mook.ForceJumpOutOfBike`.
    pub fn leaping() -> Self {
        Self {
            leaps: true,
            catches_bullets: false,
            ..Self::new(Vec2::ZERO)
        }
    }

    /// `fallDeathThreshold`.
    fn deadly_speed(&self) -> f32 {
        if self.leaps { 430.0 } else { DEADLY_FALL_SPEED }
    }

    fn cell(&self, kind: MookKind, mook: &Mook) -> (usize, usize) {
        let step = |time: f32| (time / FALLEN_FRAME_TIME) as usize;
        match self.fallen {
            Some(time) if kind == MookKind::UndeadBomber => match step(time) {
                step @ 0..6 => (18 + step, 3),
                _ => (24 + (time / 0.025) as usize % 8, 3),
            },
            Some(time) if time < LYING_TIME => (20 + step(time).min(5), 3),
            Some(time) => (25 + step(time - LYING_TIME).min(6), 3),
            None if self.leaps => kind.jump_cell(mook.vel, mook.frame),
            None if self.rolls => (21 + (mook.frame.max(0) % 10) as usize, 1),
            None if self.tumbles => {
                let (col, count, row) = match kind {
                    MookKind::AlienMelter => (20, 12, 2),
                    MookKind::AlienMosquito | MookKind::LostSoul => (10, 13, 6),
                    _ => (9, 10, 5),
                };
                (col + mook.frame.max(0) as usize % count, row)
            }
            None if self.forwards => (back_flying_cell(mook.vel).0, 11),
            None => back_flying_cell(mook.vel),
        }
    }

    /// `Mook.Land`. False if he goes on at once.
    fn land(&mut self, kind: MookKind, mook: &mut Mook, fall_speed: f32) -> bool {
        let speed = mook.vel.x.abs();
        if self.leaps {
            mook.vel = Vec2::ZERO;
            return false;
        }
        if kind == MookKind::UndeadBomber && fall_speed > 210.0 {
            // `isBouncy`.
            mook.vel = Vec2::new(mook.vel.x * 0.9, 50.0 + fall_speed * 0.3);
            if mook.vel.x.abs() > 90.0 {
                self.tumbles = true;
                mook.vel += Vec2::new(-0.1 * mook.vel.x, 20.0);
            }
        } else if speed > 300.0 && !self.rolls {
            self.tumbles = true;
            mook.vel = Vec2::new(mook.vel.x * 0.3, 160.0 + fall_speed * 0.25);
        } else if !self.rolls && (speed > 200.0 || fall_speed > 270.0 && speed > 50.0) {
            mook.vel = Vec2::new(mook.vel.x * 0.7, 50.0 + fall_speed * 0.25);
            if mook.vel.x.abs() > 90.0 {
                self.tumbles = true;
                mook.vel.x *= if fall_speed < 145.0 { 0.6 } else { 0.8 };
                mook.vel.y += 30.0;
            }
        } else if kind.lands_on_face() {
            self.fallen = Some(0.0);
            if speed > 0.0 && !self.rolls {
                mook.facing = -mook.vel.x.signum();
            }
            mook.vel.x = 0.0;
        } else {
            mook.vel = Vec2::new(mook.vel.x * 0.5, 80.0);
            return false;
        }
        true
    }
}

/// `Mook.SetBackFlyingFrame`: a somersault that follows the path.
pub(crate) fn back_flying_cell(path: Vec2) -> (usize, usize) {
    let turn = path.y.atan2(path.x.abs()) / std::f32::consts::PI + 0.5;
    (12 - (turn * 12.99) as usize, 8)
}

/// Flight of the thrown enemies: they knock down who stands in their way,
/// bounce, fall on their faces, and get up (`Mook.Update` and `Mook.Land`).
#[allow(clippy::too_many_arguments)]
pub fn update_thrown_mooks(
    mut commands: Commands,
    time: Res<Time>,
    mut grid: ResMut<TerrainGrid>,
    mut fb: crate::player::PlayerFeedback,
    mut enemy_booms: Option<ResMut<Messages<crate::player::EnemyExplosion>>>,
    sprites: Option<Res<DoodadSprites>>,
    mut thrown_q: Query<(Entity, &mut ThrownMook, &mut Sprite)>,
    mut mooks: Query<(
        Entity,
        &mut Mook,
        &mut MookExtra,
        &mut Transform,
        Has<ThrownMook>,
    )>,
    mut guns: Query<&mut Visibility, With<MookGun>>,
) {
    if fb.cutscene.as_deref().is_some_and(|c| c.active)
        || fb.fail.as_deref().is_some_and(|f| f.active)
        || fb.hitstop.as_deref().is_some_and(|h| h.active())
    {
        return;
    }
    let slow = if fb.time_slow.as_deref().is_some_and(|ts| ts.timer > 0.0) {
        0.25
    } else {
        1.0
    };
    let dt = time.delta_secs().clamp(0.0, 0.0334) * slow;
    for (entity, mut thrown, mut sprite) in &mut thrown_q {
        let Ok((_, mut mook, mut ex, mut tf, _)) = mooks.get_mut(entity) else {
            continue;
        };
        if !mook.alive {
            continue;
        }
        if let Some(force) = thrown.shot.take() {
            let feet = feet_of(&tf, ex.kind.frame_dims().2);
            gore::gush(&mut fb.vfx, ex.kind, feet, feet.y + 8.0, force);
            batter_mook(
                &mut commands,
                &mut fb,
                &mut enemy_booms,
                sprites.as_deref(),
                (entity, &mut mook, &mut ex, &tf),
                ENEMY_BULLET_DAMAGE,
                force,
            );
            if !mook.alive {
                continue;
            }
        }
        let offset_y = ex.kind.frame_dims().2;
        let from = feet_of(&tf, offset_y);
        mook.vel.y = (mook.vel.y - MOOK_GRAVITY * dt).max(MOOK_MAX_FALL);
        ex.blast_x *= (1.0 - 4.0 * dt).max(0.0);
        let vel = mook.vel + Vec2::new(ex.blast_x, 0.0);
        let (feet, hit_x, hit_y) = move_and_collide(&grid, from, ex.kind.half(), vel * dt);
        tf.translation.x = feet.x;
        tf.translation.y = feet.y + offset_y;
        if feet.y < -TILE * 3.0 {
            mook.alive = false;
            commands.entity(entity).try_despawn();
            commands.entity(mook.gun).try_despawn();
            continue;
        }

        if hit_x {
            mook.vel.x = 0.0;
        }
        if hit_x && vel.x.abs() > 300.0 {
            // `Mook.RunMovement`: he crashes into the wall.
            mook.vel = Vec2::new(-210.0 * vel.x.signum(), 60.0);
            thrown.tumbles = true;
            let center = feet + Vec2::new(0.0, 6.0);
            crate::player::bros::damage_ground_range(&mut grid, &mut fb, center, 20.0, 15);
            let force = mook.vel;
            batter_mook(
                &mut commands,
                &mut fb,
                &mut enemy_booms,
                sprites.as_deref(),
                (entity, &mut mook, &mut ex, &tf),
                4,
                force,
            );
        }
        mook.grounded = hit_y && vel.y < 0.0;
        if hit_y {
            mook.vel.y = 0.0;
        }
        let is_undead_bomber = ex.kind == MookKind::UndeadBomber;
        if let Some(time) = &mut thrown.fallen {
            let groans = is_undead_bomber && *time < BOMBER_GROAN;
            *time += dt;
            mook.vel.x = 0.0;
            if groans && *time >= BOMBER_GROAN {
                emit_sfx(&mut fb.sfx, Sfx::BomberDizzy);
            }
            if is_undead_bomber {
                if *time > BOMBER_LYING_TIME {
                    mook.alive = false;
                    commands.entity(entity).try_despawn();
                    commands.entity(mook.gun).try_despawn();
                    blow_up(&mut commands, ex.kind, feet, false);
                    continue;
                }
            } else if *time > LYING_TIME + 6.0 * FALLEN_FRAME_TIME {
                ex.was_grounded = mook.grounded;
                ex.fall_start_y = feet.y;
                commands.entity(entity).remove::<ThrownMook>();
            }
        } else if mook.grounded {
            let bloody = ex.kind == MookKind::Skinless;
            let dust = puff_dust(DustKind::Land, feet, vel.x, vel.x.signum(), bloody);
            if -vel.y > LAND_DUST_MIN_FALL {
                emit_vfx(&mut fb.vfx, dust);
            }
            if is_undead_bomber && ex.suicide_armed {
                // `MookSuicideUndead.Land` after the start of his charge.
                mook.alive = false;
                commands.entity(entity).try_despawn();
                commands.entity(mook.gun).try_despawn();
                blow_up(&mut commands, ex.kind, feet, false);
                continue;
            }
            if vel.y < -thrown.deadly_speed() && ex.kind != MookKind::Skinless {
                // `Mook.FallDamage`. Who survives it bounces no more.
                mook.vel.x = 0.0;
                batter_mook(
                    &mut commands,
                    &mut fb,
                    &mut enemy_booms,
                    sprites.as_deref(),
                    (entity, &mut mook, &mut ex, &tf),
                    5,
                    Vec2::new(0.0, 160.0),
                );
                if !mook.alive {
                    continue;
                }
            }
            if !thrown.land(ex.kind, &mut mook, -vel.y) {
                mook.grounded = false;
                ex.was_grounded = false;
                ex.fall_start_y = feet.y;
                commands.entity(entity).remove::<ThrownMook>();
            }
            if thrown.fallen.is_none() && !thrown.leaps {
                emit_sfx(&mut fb.sfx, Sfx::BodyFall);
            }
        } else if mook.vel.x != 0.0 {
            mook.facing = mook.vel.x.signum();
        }

        mook.frame_counter += dt;
        while mook.frame_counter > SOMERSAULT_FRAME_TIME {
            mook.frame_counter -= SOMERSAULT_FRAME_TIME;
            mook.frame += 1;
        }
        let (col, row) = thrown.cell(ex.kind, &mook);
        sprite.rect = Some(frame_rect(col, row, 32.0));
        sprite.flip_x = mook.facing < 0.0;
        thrown.trace.0 -= dt;
        if thrown.forwards && thrown.fallen.is_none() && thrown.trace.0 < 0.0 {
            // `MookSuicideUndead.CreateFaderTrailInstance`.
            let color = [(0.72, 0.01), (0.51, 0.02)][thrown.trace.1 as usize % 2];
            thrown.trace = (0.02, thrown.trace.1 + 1);
            let sprite = Sprite {
                color: Color::srgba(color.0, color.1, 0.0, 0.5),
                ..sprite.clone()
            };
            let ghost = crate::player::bros::brade::BradeAfterimage {
                timer: 0.3,
                max_time: 0.3,
                alpha: 0.5,
            };
            let z = tf.translation.z - 0.0005;
            commands.spawn((
                ghost,
                sprite,
                Transform::from_xyz(feet.x, feet.y + offset_y, z),
            ));
        }
        if let Ok(mut gun) = guns.get_mut(mook.gun) {
            *gun = Visibility::Hidden;
        }

        // `Map.HitLivingUnits`, or `Map.KnockMooks` for a slower one.
        let vel = mook.vel;
        let (speed, side) = (vel.x.abs(), vel.x.signum());
        let hits = speed > 200.0 || vel.y < -300.0;
        let is_harmless = thrown.fallen.is_some() || thrown.rolls || thrown.leaps;
        if is_harmless || !mook.alive || !hits && speed <= 150.0 {
            continue;
        }
        let point = feet + Vec2::new(-3.0 * side, 2.0);
        let reach = Vec2::new(7.0, if hits { 2.0 } else { 3.0 });
        let force = Vec2::new(vel.x * 0.5, 170.0);
        let mut struck = false;
        for (victim, mut other, mut ex, tf, flies) in &mut mooks {
            let feet = feet_of(&tf, ex.kind.frame_dims().2);
            if flies
                || !(other.alive && other.grounded)
                || !unit_in_reach(point, reach, feet, ex.kind.unit_size())
            {
                continue;
            }
            struck = true;
            if !ex.kind.is_heavy() && ex.kind != MookKind::AlienBrute {
                other.vel = force;
                other.grounded = false;
            }
            if hits {
                batter_mook(
                    &mut commands,
                    &mut fb,
                    &mut enemy_booms,
                    sprites.as_deref(),
                    (victim, &mut other, &mut ex, &tf),
                    if speed > 300.0 { 24 } else { 4 },
                    force,
                );
                break;
            }
            if ex.tumbles() {
                if ex.has_shield {
                    let at = tf.translation.truncate();
                    disarm_shield(&mut other, &mut ex, at, &mut fb.sfx, &mut fb.vfx);
                }
                commands.entity(victim).insert(ThrownMook::knocked());
            }
        }
        if struck && let Ok((_, mut mook, mut ex, tf, _)) = mooks.get_mut(entity) {
            let falls = vel.y < 0.0;
            thrown.tumbles |= hits || falls;
            mook.vel = match (hits, falls) {
                (true, true) => Vec2::new(vel.x * 0.4, 150.0),
                (true, false) => Vec2::new(vel.x * 0.6, vel.y),
                (false, true) => Vec2::new(vel.x * 0.25, 100.0),
                (false, false) => Vec2::new(vel.x * 0.4, vel.y),
            };
            if hits && ex.kind != MookKind::Skinless {
                // `Mook.DamageSelfOnMookCollision`.
                let force = mook.vel;
                batter_mook(
                    &mut commands,
                    &mut fb,
                    &mut enemy_booms,
                    sprites.as_deref(),
                    (entity, &mut mook, &mut ex, &tf),
                    4,
                    force,
                );
            }
        }
    }
}

/// `AlienBrute.HeadCollision`: `blindTime` 1.2 s and a wait of 1.6 s.
fn daze_brute(brute: &mut Mook, hunt: &mut BruteHunt) {
    hunt.on = true;
    hunt.halt(1.6);
    brute.stun = brute.stun.max(1.2);
    brute.vel = Vec2::new(-70.0 * brute.facing, 50.0);
    brute.grounded = false;
}

/// Moves the thrown bodies (`TestVanDammeAnim.RunDeadGravity`): they bounce off
/// walls, slide over floors, and fall again with the floor under them.
pub fn update_mook_corpses(
    mut commands: Commands,
    time: Res<Time>,
    grid: Option<Res<TerrainGrid>>,
    clock: EnemyClock,
    mut q: Query<
        (Entity, &mut MookCorpse, &mut Transform, &mut Sprite),
        (Without<Strung>, Without<Impaled>),
    >,
) {
    if is_frozen(&clock) {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    for (entity, mut c, mut tf, mut sprite) in &mut q {
        c.life -= dt;
        c.time += dt;
        if c.life <= 0.0 {
            commands.entity(entity).try_despawn();
            continue;
        }
        let feet = c.feet(&tf);
        if c.grounded
            && let Some(grid) = grid.as_deref()
            && !standing_on_solid(grid, feet, MOOK_HALF.x)
        {
            // Floor beneath the corpse was destroyed: unground and fall!
            c.grounded = false;
            c.time = 0.0;
        }
        if c.grounded {
            c.vel.x *= 1.0 - (CORPSE_FRICTION * dt).min(1.0);
            if c.vel.x.abs() < 1.0 {
                c.vel.x = 0.0;
            }
            if let Some(grid) = grid.as_deref() {
                let slide = Vec2::new(c.vel.x * dt, 0.0);
                tf.translation.x = move_and_collide(grid, feet, c.kind.half(), slide).0.x;
            }
        } else {
            c.vel.y = (c.vel.y - MOOK_GRAVITY * dt).max(MOOK_MAX_FALL);
            if let Some(grid) = grid.as_deref() {
                let (moved, hit_x, hit_y) = move_and_collide(grid, feet, c.kind.half(), c.vel * dt);
                if hit_x {
                    c.vel.x = -c.vel.x * 0.45;
                }
                if hit_y && c.vel.y < 0.0 {
                    c.grounded = true;
                    c.time = 0.0;
                    c.vel.y = 0.0;
                }
                tf.translation.x = moved.x;
                tf.translation.y = moved.y + c.kind.frame_dims().2;
                if moved.y < -TILE * 3.0 {
                    commands.entity(entity).try_despawn();
                    continue;
                }
            } else {
                tf.translation.x += c.vel.x * dt;
                tf.translation.y += c.vel.y * dt;
            }
        }
        sprite.rect = Some(c.cell(c.grounded));
        if c.life < 1.2 {
            let alpha = (c.life / 1.2).clamp(0.0, 1.0);
            sprite.color = Color::srgba(1.0, 1.0, 1.0, alpha);
        }
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_enemy_bullets(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    clock: EnemyClock,
    mut player_q: Query<(
        &mut Player,
        &mut Transform,
        Option<&PlayerIntro>,
        Option<&mut crate::player::PlayerLife>,
        &mut Parachute,
    )>,
    mut tanks: Query<
        (
            Entity,
            &mut crate::player::bros::tank_bro_tank::TankBroTank,
            &Transform,
        ),
        (Without<Player>, Without<EnemyBullet>),
    >,
    mut bullets: Query<(Entity, &mut EnemyBullet, &mut Transform, &mut Sprite), Without<Player>>,
    mut riders: Query<(&mut OnBack, &Transform), (Without<Player>, Without<EnemyBullet>)>,
    mut thrown: Query<(&mut ThrownMook, &Transform), (Without<Player>, Without<EnemyBullet>)>,
    mut enemy_booms: Option<MessageReader<crate::player::EnemyExplosion>>,
    mut own_booms: Option<MessageReader<crate::player::Explosion>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
) {
    if clock.cutscene.is_some_and(|c| c.active)
        || clock.fail.is_some_and(|f| f.active)
        || clock.hitstop.is_some_and(|h| h.active())
    {
        return;
    }
    let boarded = clock.extraction.is_some_and(|e| e.is_boarded());
    let slow = if clock.time_slow.is_some_and(|ts| ts.timer > 0.0) {
        0.25
    } else {
        1.0
    };
    let dt = time.delta_secs().clamp(0.0, 0.0334) * slow;
    let world_size = grid.world_size();
    let piloted_tank = clock.buffs.as_deref().and_then(|b| b.tank_bro.piloting);
    let mut rider = riders.single_mut().ok().map(|(back, tf)| {
        let center = feet_of(tf, SPRITE_OFFSET_Y) + Vec2::new(0.0, 9.5);
        (back, center)
    });
    if let Some(reader) = enemy_booms.as_mut() {
        let buff_invuln = clock.buffs.as_deref().is_some_and(|b| b.is_invulnerable());
        for &eb in reader.read() {
            if let Some((back, center)) = &mut rider
                && center.distance(eb.pos) <= eb.radius + 7.5
            {
                let away_x = if center.x >= eb.pos.x { 1.0 } else { -1.0 };
                back.kill(Vec2::new(away_x * 200.0, 220.0));
            }
            for (te, mut tank, ttf) in &mut tanks {
                let tank_feet = ttf.translation.truncate()
                    - Vec2::new(0.0, crate::player::bros::tank_bro_tank::TANK_OFFSET_Y);
                let tank_center = tank_feet + Vec2::new(0.0, 14.0);
                if tank_center.distance(eb.pos) <= eb.radius + 15.0 {
                    let is_piloted = piloted_tank == Some(te);
                    crate::player::bros::tank_bro_tank::damage_tank(
                        &mut tank, eb.damage, false, is_piloted,
                    );
                }
            }
            if !boarded
                && piloted_tank.is_none()
                && !buff_invuln
                && let Ok((mut player, mut player_tf, intro, life, _)) = player_q.single_mut()
                && !intro.is_some_and(|i| i.pending)
                && !life.as_deref().is_some_and(|l| l.dead)
            {
                let feet = feet_of(&player_tf, SPRITE_OFFSET_Y);
                let center = feet + Vec2::new(0.0, 9.5);
                if center.distance(eb.pos) <= eb.radius + 7.5 {
                    if let Some(mut life) = life {
                        if !life.dead && life.invuln <= 0.0 {
                            life.dead = true;
                            life.timer = 1.8;
                            life.hit_applied = false;
                            let away_x = if center.x >= eb.pos.x { 1.0 } else { -1.0 };
                            player.vel = Vec2::new(away_x * 200.0, 220.0);
                        }
                    } else {
                        reset_to_spawn(&mut player, &mut player_tf);
                    }
                }
            }
        }
    }
    for (entity, mut bullet, mut tf, _sprite) in &mut bullets {
        bullet.life -= dt;
        let prev = tf.translation.truncate();
        let next = prev + bullet.vel * dt;
        tf.translation.x = next.x;
        tf.translation.y = next.y;
        let out = next.x < 0.0 || next.y < 0.0 || next.x > world_size.x || next.y > world_size.y;
        let samples = bullet_sweep_samples(Some(&grid), prev, next, Vec2::splat(3.0), true);
        let mut hit = false;
        // Both piloted and pilotless TankBroTank entities absorb enemy bullets.
        for (te, mut tank, ttf) in &mut tanks {
            let tank_feet = ttf.translation.truncate()
                - Vec2::new(0.0, crate::player::bros::tank_bro_tank::TANK_OFFSET_Y);
            let tank_center = tank_feet + Vec2::new(0.0, 14.0);
            if samples
                .iter()
                .any(|&sp| rect_contains(tank_center, Vec2::new(15.0, 15.0), sp))
            {
                let is_piloted = piloted_tank == Some(te);
                crate::player::bros::tank_bro_tank::damage_tank(&mut tank, 1, false, is_piloted);
                hit = true;
                break;
            }
        }
        for (mut thrown, mtf) in thrown.iter_mut().filter(|(t, _)| t.catches_bullets) {
            let center = feet_of(mtf, SPRITE_OFFSET_Y) + Vec2::new(0.0, 6.0);
            let half = Vec2::new(8.0, 9.0);
            if !hit && samples.iter().any(|&sp| rect_contains(center, half, sp)) {
                thrown.shot = Some(Vec2::new(bullet.vel.x * 0.3, 90.0));
                hit = true;
            }
        }
        if !hit
            && !boarded
            && piloted_tank.is_none()
            && let Ok((mut player, mut player_tf, intro, life, mut chute)) = player_q.single_mut()
            && !intro.is_some_and(|i| i.pending)
            && !life.as_deref().is_some_and(|l| l.dead)
        {
            let feet = feet_of(&player_tf, SPRITE_OFFSET_Y);
            let center = feet + Vec2::new(0.0, 9.5);
            let half = Vec2::new(7.5, 11.5);
            // The mook on his back takes the bullets from behind.
            let first = samples.iter().find_map(|&sp| {
                let shields = rider
                    .as_ref()
                    .is_some_and(|(_, center)| rect_contains(*center, half, sp));
                (shields || rect_contains(center, half, sp)).then_some(shields)
            });
            if first == Some(true)
                && let Some((back, _)) = &mut rider
            {
                back.kill(Vec2::new(bullet.vel.x * 0.3, 90.0));
                hit = true;
            } else if first.is_some() {
                if let Some(mut life) = life {
                    if !life.dead && life.invuln <= 0.0 {
                        life.dead = true;
                        life.timer = 1.8; // HeroController.broRespawnDelay
                        life.hit_applied = false;
                    }
                } else {
                    reset_to_spawn(&mut player, &mut player_tf);
                }
                hit = true;
            } else {
                hit = chute.takes_shot(feet, &samples, life.map(Mut::into_inner));
            }
        }
        let mut end = next;
        if !hit {
            if let Some((tx, ty, at)) = sweep_hit_solid_cell(&grid, prev, next, Vec2::splat(3.0)) {
                hit = true;
                end = ring_at_wall(prev, at, (tx, ty));
            }
            hit |= bullet.life <= 0.0 || out;
        }
        if hit {
            if !out {
                let pop = VfxEvent::ProjectilePop {
                    pos: end,
                    large: false,
                };
                emit_vfx(&mut vfx, pop);
            }
            commands.entity(entity).try_despawn();
        }
    }

    // `Map.ExplodeUnits` (`Map.cs:3919-3926`): player's own rockets/grenades/
    // dynamite do NOT deal friendly-fire damage in Campaign, but `knockSelf: true`
    // launches the hero with the blast shockwave (enabling rocket-jumps & bomb knockback).
    if let Some(booms) = own_booms.as_mut() {
        for boom in booms.read() {
            if !boarded
                && piloted_tank.is_none()
                && let Ok((mut player, player_tf, intro, life, mut chute)) = player_q.single_mut()
                && !intro.is_some_and(|i| i.pending)
                && !life.as_deref().is_some_and(|l| l.dead)
            {
                let feet = feet_of(&player_tf, SPRITE_OFFSET_Y);
                let center = feet + Vec2::new(0.0, 9.5);
                let diff = center - boom.pos;
                let dist = diff.length();
                if dist < boom.radius * 1.15 {
                    let denom = dist.max(65.0);
                    let kx = (diff.x / denom) * 240.0;
                    let ky = (diff.y / denom) * 240.0 + 220.0;
                    player.vel.x = (player.vel.x + kx).clamp(-280.0, 280.0);
                    player.vel.y = (player.vel.y + ky).clamp(-400.0, 340.0);
                    player.grounded = false;
                    chute.knock(ky, life.map(Mut::into_inner));
                }
            }
        }
    }
}

/// `RescueBro.Free` + `CheckRescueBros` + `RunBreakingConstraintsAnim` /
/// `RunAwaitingSpawnAnim`: freed Hobro plays rope-break animation when the
/// hero is within 12 px, then grants +1 life and swaps to the rescued bro.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_rescue(
    time: Res<Time>,
    grid: Option<Res<TerrainGrid>>,
    active: Option<Res<ActiveBroDef>>,
    cutscene: Option<Res<CutsceneState>>,
    fail: Option<Res<crate::flow::MissionFail>>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    player_q: Query<(&Transform, Option<&PlayerIntro>, Option<&PlayerLife>), With<Player>>,
    mut rescues: Query<
        (&mut Rescue, &mut Sprite, &mut Transform, &mut Visibility),
        (Without<HudLivesText>, Without<Player>),
    >,
    mut lives: ResMut<PlayerLives>,
    hud_sprites: ResMut<HudSprites>,
    mut lives_text: Query<&mut Sprite, (With<HudLivesText>, Without<Rescue>)>,
    mut pending: ResMut<PendingBroSwitch>,
    mut unlocks: Option<ResMut<BroUnlocks>>,
    settings: Option<Res<crate::save::GameSettings>>,
    mut cutscene_queue: ResMut<CutsceneQueue>,
    mut seen_intros: ResMut<SeenIntros>,
) {
    if cutscene.is_some_and(|c| c.active) || fail.is_some_and(|f| f.active) {
        return;
    }
    let Ok((ptf, intro, life)) = player_q.single() else {
        return;
    };
    if intro.is_some_and(|i| i.pending) || life.is_some_and(|l| l.dead) {
        return;
    }
    let feet = ptf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
    let t = time.delta_secs().clamp(0.0, 0.0334);
    for (mut r, mut sprite, mut tf, mut vis) in &mut rescues {
        if r.done {
            continue;
        }
        if r.freed
            && r.state == 0
            && let Some(grid) = grid.as_deref()
        {
            let hfeet = tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
            if !standing_on_solid(grid, hfeet, MOOK_HALF.x) || r.vel_y != 0.0 {
                r.vel_y = (r.vel_y - MOOK_GRAVITY * t).max(MOOK_MAX_FALL);
                let (moved, _, hit_y) =
                    move_and_collide(grid, hfeet, MOOK_HALF, Vec2::new(0.0, r.vel_y * t));
                tf.translation.x = moved.x;
                tf.translation.y = moved.y + SPRITE_OFFSET_Y;
                if hit_y && r.vel_y < 0.0 {
                    r.vel_y = 0.0;
                }
                if moved.y < -TILE * 3.0 {
                    r.done = true;
                    *vis = Visibility::Hidden;
                    continue;
                }
            }
        }
        let hfeet = tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
        match r.state {
            0 => {
                sprite.rect = Some(Rect::new(0.0, 0.0, 32.0, 32.0));
                if r.freed && (feet.x - hfeet.x).abs() <= 12.0 && (feet.y - hfeet.y).abs() <= 12.0 {
                    r.state = 1;
                    r.frame = 0;
                    r.frame_counter = 0.0;
                    *vis = Visibility::Inherited;
                }
            }
            1 => {
                r.frame_counter += t;
                while r.frame_counter > 0.0667 {
                    r.frame_counter -= 0.0667;
                    r.frame += 1;
                }
                let col = 21 + r.frame.clamp(0, 9) as usize;
                sprite.rect = Some(Rect::new(
                    col as f32 * 32.0,
                    0.0,
                    (col + 1) as f32 * 32.0,
                    32.0,
                ));
                if r.frame >= 11 {
                    r.state = 2;
                    r.frame = 0;
                    r.frame_counter = 0.0;
                    r.timer = 0.0;
                }
            }
            2 => {
                r.frame_counter += t;
                while r.frame_counter > 0.0333 {
                    r.frame_counter -= 0.0333;
                    r.frame += 1;
                }
                let col = 30 + r.frame.rem_euclid(2) as usize;
                sprite.rect = Some(Rect::new(
                    col as f32 * 32.0,
                    0.0,
                    (col + 1) as f32 * 32.0,
                    32.0,
                ));
                r.timer += t;
                if r.timer > 0.45 {
                    r.done = true;
                    *vis = Visibility::Hidden;
                    lives.0 += 1;
                    emit_sfx(&mut sfx, Sfx::Rescue);
                    let digit = (lives.0 as usize).min(9);
                    if let Some(handle) = hud_sprites.lives.get(digit) {
                        for mut text in &mut lives_text {
                            text.image = handle.clone();
                        }
                    }
                    // `HeroController.SwapBro` + `HeroUnlockController.FreeBro` /
                    // `CheckFreedBrosUnlocks(announce: true)`: unlock new bros
                    // at original rescue thresholds, swap in place, and play
                    // `BroIntroRoot` only for newly unlocked bros.
                    let cur = pending
                        .0
                        .or_else(|| active.as_ref().map(|a| a.0))
                        .unwrap_or(crate::assets::bro_defs::BROS[0]);
                    let ironbro = settings.as_deref().is_some_and(|s| s.mode.is_ironbro());
                    let (next, play_intro) = if let Some(u) = unlocks.as_deref_mut() {
                        u.free_bro();
                        u.select_next_bro_for_mode(cur.id, true, ironbro)
                    } else {
                        (next_bro_def(cur), true)
                    };
                    pending.0 = Some(next);
                    pending.1 = false;
                    if play_intro
                        && let Some(slot) = seen_intros.0.get_mut(next.id)
                        && !*slot
                    {
                        *slot = true;
                        if crate::assets::bro_intros::by_id(next.id).is_some() {
                            cutscene_queue.0 = Some(next.id);
                        } else {
                            emit_sfx(&mut sfx, Sfx::AnnouncerBro);
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

/// Grenade `Grenade.Death` damage: 25 damage, 48 px range kills Mooks and
/// damages PureEvil; friendly fire is off.
pub fn apply_flash_stun(
    mut events: MessageReader<crate::player::FlashStun>,
    mut neural_pulses: Option<ResMut<Messages<crate::player::NeuraliserPulse>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mut mooks: Query<(&mut Mook, &Transform)>,
) {
    for ev in events.read() {
        for (mut mook, tf) in &mut mooks {
            if mook.alive && tf.translation.truncate().distance(ev.pos) <= ev.radius {
                mook.stun = mook.stun.max(3.0);
            }
        }
    }
    if let Some(np) = neural_pulses.as_deref_mut() {
        for ev in np.drain() {
            for (mut mook, tf) in &mut mooks {
                let mpos = tf.translation.truncate();
                if mook.alive
                    && (mpos.x - ev.pos.x).abs() <= ev.radius + 8.0
                    && (mpos.y - ev.pos.y).abs() <= ev.radius + 10.0
                {
                    let newly_blinded = mook.stun < ev.blind_time * 0.5;
                    mook.stun = mook.stun.max(ev.blind_time);
                    if newly_blinded {
                        emit_vfx(
                            &mut vfx,
                            VfxEvent::AlertBubble {
                                pos: mpos + Vec2::new(0.0, 14.0),
                            },
                        );
                    }
                }
            }
        }
    }
}

/// Demolition Bro Freeze Bomb: freezes Mooks solid in icy blue tint for 4.5 s.
pub fn apply_freeze_pulse(
    mut events: MessageReader<crate::player::FreezePulse>,
    mut mooks: Query<(&mut Mook, &Transform, &mut Sprite)>,
) {
    for ev in events.read() {
        for (mut mook, tf, mut sprite) in &mut mooks {
            if mook.alive && tf.translation.truncate().distance(ev.pos) <= ev.radius {
                mook.stun = mook.stun.max(4.5);
                sprite.color = Color::srgb(0.45, 0.85, 1.0);
            }
        }
    }
}

/// `MookRiotShield.DisarmShield`.
pub(crate) fn disarm_shield(
    mook: &mut Mook,
    ex: &mut MookExtra,
    center: Vec2,
    sfx: &mut Option<ResMut<Messages<Sfx>>>,
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
) {
    ex.has_shield = false;
    mook.vel.y = mook.vel.y.max(70.0);
    mook.grounded = false;
    emit_sfx(sfx, Sfx::TileBreakStone);
    emit_vfx(
        vfx,
        VfxEvent::BlockDestroyed {
            pos: center + Vec2::new(mook.facing * 8.0, 4.0),
            kind: crate::vfx::BlockDebrisKind::Stone,
            blast_origin: center,
        },
    );
}

/// Frightens the enemies in reach of every [`crate::player::PanicPulse`]
/// (`Map.PanicUnits` and `Mook.Panic`). An enemy that already panics runs on in
/// the same direction, only the time can grow.
pub fn apply_panic_pulses(
    mut events: MessageReader<crate::player::PanicPulse>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mut mooks: Query<(&mut Mook, &mut MookExtra, &Transform), Without<Strung>>,
    mut satans: Query<(&PureEvil, &mut SatanAi, &Transform)>,
) {
    for ev in events.read() {
        let away = |feet: Vec2| if feet.x >= ev.pos.x { 1.0 } else { -1.0 };
        let reaches = |feet: Vec2, size: Vec2| {
            (feet.x - ev.pos.x).abs() - ev.reach.x < size.x
                && (feet.y + size.y * 0.5 + 3.0 - ev.pos.y).abs() - ev.reach.y < size.y
        };
        for (mut mook, mut ex, tf) in &mut mooks {
            let feet = feet_of(tf, ex.kind.frame_dims().2);
            if !mook.alive
                // The port has one timer for freezing, blinding, and stunning.
                // Only the first two block the panic, and they last long.
                || mook.stun > ev.time
                || ex.kind == MookKind::AlienBrute
                || !reaches(feet, ex.kind.unit_size())
            {
                continue;
            }
            if ex.panic <= 0.0 {
                ex.panic_dir = match ev.flee {
                    crate::player::Flee::Away => away(feet),
                    crate::player::Flee::Side(side) => side,
                    crate::player::Flee::Onward => mook.facing,
                };
                if ex.has_shield {
                    let center = tf.translation.truncate();
                    disarm_shield(&mut mook, &mut ex, center, &mut sfx, &mut vfx);
                }
                if ex.burning <= 0.0 {
                    emit_sfx(&mut sfx, ex.kind.voice(Sfx::MookPanic));
                }
            }
            ex.panic = ex.panic.max(ev.time);
        }
        for (evil, mut ai, tf) in &mut satans {
            let feet = feet_of(tf, SPRITE_OFFSET_Y);
            if !evil.alive || ai.invuln > 0.0 || !reaches(feet, MookKind::Regular.unit_size()) {
                continue;
            }
            if ai.panic_timer <= 0.0 {
                ai.flee_dir = match ev.flee {
                    crate::player::Flee::Away => away(feet),
                    crate::player::Flee::Side(side) => side,
                    crate::player::Flee::Onward => ai.facing,
                };
            }
            ai.panic_timer = ai.panic_timer.max(ev.time);
        }
    }
}

/// Range of a blast that only knocks, in ranges of its damage.
const KNOCK_RANGE: f32 = 1.3;

/// `Map.ExplodeUnits`.
struct Blast {
    pos: Vec2,
    range: f32,
    force: f32,
    /// `yI`: it grows with every unit near the middle.
    lift: f32,
}

impl Blast {
    fn new(pos: Vec2, (range, force): (f32, f32)) -> Self {
        Self {
            pos,
            range,
            force,
            lift: 300.0,
        }
    }

    /// The distance to a unit, and the force that throws it.
    fn strike(&mut self, feet: Vec2, kind: MookKind) -> (f32, Vec2) {
        let mut way = feet + Vec2::new(0.0, kind.unit_size().y * 0.5) - self.pos;
        let dist = way.length();
        if dist <= self.range && way.x.abs() < self.range * 0.4 {
            way.x *= 0.66;
            self.lift *= 1.5;
        }
        let force = way / dist.max(1.0) * self.force + Vec2::new(0.0, self.lift);
        (dist, force)
    }
}

/// The blasts that are more than fire and splinters.
#[derive(SystemParam)]
pub struct OtherBlasts<'w, 's> {
    time: Option<Res<'w, Time>>,
    noisy: Option<ResMut<'w, Messages<crate::player::NoisyExplosion>>>,
    acid: Option<MessageReader<'w, 's, crate::player::AcidExplosion>>,
}

/// `MapController.DamageGround` of the weakest rockets and grenades.
const LEAST_DIG: i32 = 10;

#[derive(Clone, Copy, PartialEq)]
enum BlastKind {
    Plain,
    Noisy,
    Acid,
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
        4 | 5 | 18 | 26 | 36 | 40 | 61 => BlockDebrisKind::Wood,
        2 | 3 | 8 | 12 | 21 | 28 | 34 | 48 | 50 | 53 | 59 | 78 => BlockDebrisKind::Stone,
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

#[allow(clippy::too_many_arguments)]
pub fn apply_explosions(
    mut commands: Commands,
    mut events: MessageReader<crate::player::Explosion>,
    mut others: OtherBlasts,
    mut grid: ResMut<TerrainGrid>,
    mut terrain_hp: Option<ResMut<crate::terrain::TerrainHealth>>,
    sprites: Option<Res<DoodadSprites>>,
    mut dirty: ResMut<crate::terrain::TerrainDirty>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mut cages: Query<
        (&mut Cage, &Transform, &mut Visibility),
        (Without<Mook>, Without<PureEvil>, Without<Rescue>),
    >,
    mut rescues: Query<&mut Rescue>,
    mut mooks: Query<
        (Entity, &mut Mook, Option<&mut MookExtra>, &Transform),
        (Without<PureEvil>, Without<MookCorpse>),
    >,
    mut evils: Query<
        (Entity, &mut PureEvil, Option<&mut SatanAi>, &Transform),
        (Without<Mook>, Without<MookCorpse>),
    >,
    mut corpses: Query<
        (
            Entity,
            &mut MookCorpse,
            &Transform,
            Option<&mut Fuse>,
            Option<&mut Bursting>,
        ),
        (
            Without<Mook>,
            Without<PureEvil>,
            Without<Cage>,
            Without<Rescue>,
        ),
    >,
) {
    let plain = |b: crate::player::Explosion, kind| {
        let knock = (b.radius * KNOCK_RANGE, 200.0);
        (b, kind, (b.pos, b.radius, b.damage.max(LEAST_DIG)), knock)
    };
    let mut all_booms: Vec<_> = events.read().map(|&b| plain(b, BlastKind::Plain)).collect();
    if let Some(nb) = others.noisy.as_deref_mut() {
        all_booms.extend(nb.drain().map(|b| plain(b.0, BlastKind::Noisy)));
    }
    if let Some(blasts) = others.acid.as_mut() {
        let acid = |b: &crate::player::AcidExplosion| (b.blast, BlastKind::Acid, b.ground, b.knock);
        all_booms.extend(blasts.read().map(acid));
    }
    let seconds = others.time.as_deref().map_or(0.0, |t| t.elapsed_secs());
    for (boom, kind_of_blast, (ground, range, dig), knock) in all_booms {
        let is_noisy = kind_of_blast == BlastKind::Noisy;
        let is_acid = kind_of_blast == BlastKind::Acid;
        let (pos, radius) = (boom.pos, boom.radius);
        let look = match kind_of_blast {
            BlastKind::Plain => Some(VfxEvent::Explosion { pos, radius }),
            BlastKind::Noisy => Some(VfxEvent::NoisyExplosion { pos, radius }),
            // Each of them looks different.
            BlastKind::Acid => None,
        };
        if let Some(look) = look {
            emit_sfx(&mut sfx, Sfx::Explosion);
            emit_vfx(&mut vfx, look);
        }
        if is_noisy {
            // `NoisyCricket.MakeEffects`: `BurnUnitsAround(..., range * 1.4, setGroundAlight: true)`.
            commands.spawn((
                FirePatch::new(1.8, 1),
                Transform::from_xyz(boom.pos.x, boom.pos.y, 0.0),
            ));
        }
        let destroyed = terrain_hp.as_deref_mut().map_or_else(Vec::new, |hp| {
            crate::terrain::blast_ground(&mut grid, hp, ground, range, dig)
        });
        if !destroyed.is_empty() {
            dirty.0 = true;
            show_debris(&destroyed, boom.pos, &mut sfx, &mut vfx);
        }
        for (mut cage, tf, mut vis) in &mut cages {
            // `MapController.DamageGround` strikes them as any other block.
            let gap = (tf.translation.truncate() - ground).abs() - CAGE_HALF;
            if !cage.broken && gap.max(Vec2::ZERO).length() <= range * 0.5 {
                break_cage(&mut commands, &mut cage, &mut vis, &mut rescues);
                emit_sfx(&mut sfx, Sfx::TileBreakWood);
                emit_vfx(
                    &mut vfx,
                    VfxEvent::CageDebris {
                        pos: tf.translation.truncate(),
                    },
                );
            }
        }
        let mut blast = Blast::new(boom.pos, knock);
        for (entity, mut mook, mut extra, tf) in &mut mooks {
            if !mook.alive {
                continue;
            }
            let mpos = tf.translation.truncate();
            let kind = extra.as_deref().map(|e| e.kind).unwrap_or_default();
            let feet = feet_of(tf, kind.frame_dims().2);
            let (dist, force) = blast.strike(feet, kind);
            let away = if mpos.x >= boom.pos.x { 1.0 } else { -1.0 };
            let can_tumble = extra.as_deref().is_none_or(MookExtra::tumbles);
            if dist <= boom.radius {
                if let Some(ex) = extra.as_deref_mut()
                    && ex.has_shield
                {
                    // `MookRiotShield.Damage`: it saves him from the front.
                    disarm_shield(&mut mook, ex, mpos, &mut sfx, &mut vfx);
                    if ex.panic <= 0.0 && away != mook.facing {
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
                let left = extra.as_deref().map_or(1, |e| e.hp) - boom.damage;
                if left > 0 {
                    if let Some(ex) = extra.as_deref_mut() {
                        ex.hp = left;
                    }
                    if can_tumble {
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
            } else if dist <= if is_acid { knock.0 } else { boom.radius * 2.0 }
                && let Some(ex) = extra.as_deref_mut()
            {
                // Shockwave outside lethal radius panics (and ignites close) Mooks!
                let was_panicked = ex.panic > 0.0 || ex.burning > 0.0;
                ex.panic = ex.panic.max(2.4);
                ex.panic_dir = away;
                if !is_acid && (boom.radius >= 32.0 || is_noisy) && dist <= boom.radius * 1.45 {
                    ex.burning = ex.burning.max(2.2);
                }
                if !was_panicked {
                    emit_sfx(&mut sfx, ex.kind.voice(Sfx::MookPanic));
                }
                emit_vfx(
                    &mut vfx,
                    VfxEvent::AlertBubble {
                        pos: mpos + Vec2::new(0.0, 14.0),
                    },
                );
                if dist <= knock.0 {
                    // `Unit.Knock`, and that of the heavy ones.
                    let weight = if kind.is_heavy() || kind == MookKind::AlienBrute {
                        Vec2::new(0.05, 0.2)
                    } else {
                        Vec2::ONE
                    };
                    mook.vel = force.min(Vec2::new(f32::MAX, 400.0)) * weight;
                    mook.grounded = false;
                    if can_tumble {
                        if ex.has_shield {
                            disarm_shield(&mut mook, ex, mpos, &mut sfx, &mut vfx);
                        }
                        commands.entity(entity).insert(ThrownMook::knocked());
                    }
                }
                if is_acid && !kind.is_alien() {
                    let enemy = (entity, &mut *mook, ex, tf);
                    let seed = seconds + mpos.x;
                    let sprites = sprites.as_deref();
                    acid::cover_enemy(&mut commands, sprites, &mut vfx, enemy, force, seed);
                }
            }
        }
        for (body, mut corpse, ctf, fuse, bursting) in &mut corpses {
            let feet = corpse.feet(ctf);
            let (dist, force) = blast.strike(feet, corpse.kind);
            if dist > knock.0 {
                continue;
            }
            let hits = dist <= boom.radius;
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
                corpse.hp -= boom.damage;
                if let Some(mut fuse) = fuse {
                    fuse.cut();
                    continue;
                }
                if let Some(mut bursting) = bursting {
                    bursting.hurt(boom.damage);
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
            if tf.translation.truncate().distance(boom.pos) <= boom.radius {
                evil.health -= boom.damage;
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

/// Burning ground patch spawned by oil barrels, Molotovs, and flamethrowers:
/// flickers with `FlamePuff` flames, ignites Mooks into burning panic, burns
/// through wooden bridges/crates, and spreads to adjacent flammable tiles!
#[derive(Component, Clone, Copy, Debug)]
pub struct FirePatch {
    pub life: f32,
    pub fx_tick: f32,
    pub damage_tick: f32,
    pub spread_timer: f32,
    pub spread_left: u8,
}

impl FirePatch {
    pub fn new(life: f32, spread_left: u8) -> Self {
        Self {
            life,
            fx_tick: 0.0,
            damage_tick: 0.15,
            spread_timer: 0.65,
            spread_left,
        }
    }
}

/// Launches the tank whose base cell is at `base`, along its own axis.
fn launch_propane(
    commands: &mut Commands,
    sprites: Option<&DoodadSprites>,
    base: Vec2,
    turns: i32,
) {
    commands.spawn((
        PropaneRocket {
            speed: 40.0,
            timer: 1.25,
            smoke_tick: 0.0,
        },
        Sprite {
            image: sprites
                .map(|sp| sp.propane_barrel.clone())
                .unwrap_or_default(),
            custom_size: Some(Vec2::new(TILE, TILE * 2.0)),
            ..default()
        },
        bevy::sprite::Anchor(Vec2::new(0.0, -0.25)),
        Transform::from_xyz(base.x, base.y, Z_DOODAD + 2.0)
            .with_rotation(crate::terrain::quarter_turns(turns)),
    ));
}

/// Burns down the fuses lit by `damage_terrain_cell` (`BarrelBlock.RunExploding`):
/// the block stays in place throwing sparks, then propane launches and
/// everything else explodes.
#[allow(clippy::too_many_arguments)]
pub fn update_lit_barrels(
    mut commands: Commands,
    time: Res<Time>,
    cutscene: Option<Res<CutsceneState>>,
    fail: Option<Res<crate::flow::MissionFail>>,
    sprites: Option<Res<DoodadSprites>>,
    mut grid: ResMut<TerrainGrid>,
    mut terrain_hp: Option<ResMut<crate::terrain::TerrainHealth>>,
    mut dirty: ResMut<crate::terrain::TerrainDirty>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mut spark_tick: Local<f32>,
) {
    if grid.lit_barrels.is_empty()
        || cutscene.is_some_and(|c| c.active)
        || fail.is_some_and(|f| f.active)
    {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    *spark_tick -= dt;
    let emit_spark = *spark_tick <= 0.0;
    if emit_spark {
        *spark_tick = 0.0667;
    }
    let mut burnt = Vec::new();
    let grid = &mut *grid;
    for (&cell, fuse) in &mut grid.lit_barrels {
        *fuse -= dt;
        if *fuse <= 0.0 {
            burnt.push(cell);
        } else if emit_spark && grid.cells[cell.1][cell.0] != eggs::ACID_EGG {
            emit_vfx(
                &mut vfx,
                VfxEvent::BarrelSparks {
                    pos: Vec2::new(cell.0 as f32, cell.1 as f32) * TILE,
                },
            );
        }
    }
    for (x, y) in burnt {
        grid.lit_barrels.remove(&(x, y));
        let raw = grid.cells[y][x];
        if !matches!(raw, 16 | 17 | 37 | 42) {
            // An explosion or a collapse already set it off.
            continue;
        }
        grid.destroyed += 1;
        let crate::terrain::Rolled { variant, turns } = grid.burn_out(x, y, 0.0);
        if let Some(hp) = terrain_hp.as_deref_mut() {
            hp.hp[y][x] = 0;
        }
        dirty.0 = true;
        let pos = Vec2::new(x as f32, y as f32) * TILE;
        let variant = if raw == eggs::ACID_EGG {
            eggs::BLAST
        } else {
            variant
        };
        if raw == 17 {
            launch_propane(&mut commands, sprites.as_deref(), pos, turns);
            emit_sfx(&mut sfx, Sfx::Rocket);
        } else {
            commands.spawn((
                crate::player::BarrelExplosion { variant },
                Transform::from_xyz(pos.x, pos.y, 0.0),
            ));
        }
    }
}

/// The bright paint over the lit barrel in the cell
/// (`BarrelBlock.warningMaterial`).
#[derive(Component)]
pub struct BarrelWarning((usize, usize));

/// Whether a barrel flashes `left` s before the blast (`BarrelBlock.RunWarning`).
fn is_flashing(variant: usize, left: f32) -> bool {
    if variant == 0 {
        // Its whole fuse is 0.12 s.
        return left <= 0.053;
    }
    [(0.458, 0.5), (0.216, 0.283), (0.083, 0.15), (0.0, 0.017)]
        .iter()
        .any(|&(end, start)| left > end && left <= start)
}

pub fn flash_lit_barrels(
    mut commands: Commands,
    art: Option<Res<L1TerrainSprites>>,
    grid: Res<TerrainGrid>,
    shown: Query<(Entity, &BarrelWarning)>,
) {
    let flashes = |cell: (usize, usize), left: f32| {
        let raw = grid.cells[cell.1][cell.0];
        let variant = match raw {
            17 => 2,
            _ => crate::terrain::barrel_variant_at(&grid, cell.0, cell.1),
        };
        (matches!(raw, 16 | 17) && is_flashing(variant, left)).then_some((raw, variant))
    };
    for (paint, BarrelWarning(cell)) in &shown {
        let left = grid.lit_barrels.get(cell);
        if left.is_none_or(|&left| flashes(*cell, left).is_none()) {
            commands.entity(paint).try_despawn();
        }
    }
    for (&cell, &left) in &grid.lit_barrels {
        let Some((raw, variant)) = flashes(cell, left) else {
            continue;
        };
        if shown.iter().any(|(_, warning)| warning.0 == cell) {
            continue;
        }
        let turns = grid.rolled.get(&cell).map_or(0, |rolled| rolled.turns);
        let z = crate::terrain::Z_TILE_OVERLAY + cell.0 as f32 * 0.01 + cell.1 as f32 * 0.0001;
        commands.spawn((
            BarrelWarning(cell),
            art.as_deref()
                .map(|art| crate::terrain::warning_sprite(art, raw, variant))
                .unwrap_or_default(),
            Transform::from_xyz(cell.0 as f32 * TILE, cell.1 as f32 * TILE, z)
                .with_rotation(crate::terrain::quarter_turns(turns)),
        ));
    }
}

/// `BarrelBlock.range` of a propane tank.
const PROPANE_BLAST: f32 = 44.0;

/// Steps jet-propelled [`PropaneRocket`] cylinders (`PropaneBlock.Update`):
/// accelerates along its axis for `1.25 s`, spewing smoke & sparks, drills
/// through the blocks ahead, and blows up at metal or at the end of that time.
#[allow(clippy::too_many_arguments)]
pub fn update_propane_rockets(
    mut commands: Commands,
    time: Res<Time>,
    cutscene: Option<Res<CutsceneState>>,
    fail: Option<Res<crate::flow::MissionFail>>,
    mut grid: ResMut<TerrainGrid>,
    mut terrain_hp: Option<ResMut<crate::terrain::TerrainHealth>>,
    mut dirty: Option<ResMut<crate::terrain::TerrainDirty>>,
    mut booms: Option<ResMut<Messages<crate::player::Explosion>>>,
    mut enemy_booms: Option<ResMut<Messages<crate::player::EnemyExplosion>>>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mut rockets: Query<(Entity, &mut PropaneRocket, &mut Transform)>,
) {
    use crate::terrain::CellDamageResult;

    if cutscene.is_some_and(|c| c.active) || fail.is_some_and(|f| f.active) {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    for (ent, mut rk, mut tf) in &mut rockets {
        rk.timer -= dt;
        rk.speed += 300.0 * dt;
        let dir = (tf.rotation * Vec3::Y).truncate();
        tf.translation += (dir * rk.speed * dt).extend(0.0);
        let base = tf.translation.truncate();
        rk.smoke_tick -= dt;
        if rk.smoke_tick <= 0.0 {
            rk.smoke_tick = 0.04;
            let tail = base - dir * 6.0;
            emit_vfx(&mut vfx, VfxEvent::RocketSmoke { pos: tail });
            emit_vfx(&mut vfx, VfxEvent::BarrelSparks { pos: tail });
        }

        // `MapController.DamageGround(10, range 14)` just ahead of the tip.
        let drill = base + dir * 20.0;
        let (x0, x1, y0, y1) = crate::terrain::overlapping_cells(drill - 7.0, drill + 7.0);
        let mut slowed = false;
        for (x, y) in (y0..=y1).flat_map(|y| (x0..=x1).map(move |x| (x, y))) {
            let Some(hp) = terrain_hp.as_deref_mut() else {
                break;
            };
            if x < 0 || y < 0 {
                continue;
            }
            let (ux, uy) = (x as usize, y as usize);
            let hit = crate::terrain::damage_terrain_cell(&mut grid, hp, ux, uy, 10);
            slowed |= hit != CellDamageResult::None;
            let CellDamageResult::Destroyed(raw) = hit else {
                continue;
            };
            if let Some(d) = dirty.as_deref_mut() {
                d.0 = true;
            }
            let wood = matches!(raw, 4 | 18);
            let pos = Vec2::new(x as f32, y as f32) * TILE;
            emit_vfx(
                &mut vfx,
                VfxEvent::TileChip {
                    pos,
                    wood,
                    count: 5,
                },
            );
            emit_sfx(
                &mut sfx,
                match raw {
                    4 | 18 => Sfx::TileBreakWood,
                    2 | 8 | 21 => Sfx::TileBreakStone,
                    _ => Sfx::TileBreakDirt,
                },
            );
        }
        if slowed {
            rk.speed = (rk.speed * 0.9).max(40.0);
        }

        // Steel, barrels, pipes, buried rockets and cages (0) are "Metal".
        let metal =
            crate::terrain::sweep_hit_solid_cell(&grid, base, base + dir * 24.5, Vec2::ZERO)
                .is_some_and(|(x, y, _)| matches!(grid.cells[y][x], 0 | 13 | 16 | 17 | 28 | 35));
        if rk.timer <= 0.0 || metal {
            let pos = base + dir * 8.0;
            commands.entity(ent).try_despawn();
            if let Some(b) = booms.as_deref_mut() {
                b.write(crate::player::Explosion {
                    pos,
                    radius: PROPANE_BLAST,
                    damage: crate::player::BARREL_DAMAGE,
                });
            }
            if let Some(eb) = enemy_booms.as_deref_mut() {
                eb.write(crate::player::EnemyExplosion {
                    pos,
                    radius: PROPANE_BLAST,
                    damage: 1,
                });
            }
        }
    }
}

/// `FallingBlock.yFallingSpeed`, `maxFallSpeed`, and `bounceThreshold`.
const BLOCK_GRAVITY: f32 = 1000.0;
const BLOCK_MAX_FALL: f32 = 1200.0;
const BLOCK_BOUNCE: f32 = 200.0;

/// Falling crates, slabs and roofs: they crush soldiers and the hero, break cages,
/// and hurt Satan. The slabs stay on the ground, and the others go to pieces.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_falling_blocks(
    mut commands: Commands,
    time: Res<Time>,
    mut fb: crate::player::PlayerFeedback,
    mut grid: ResMut<TerrainGrid>,
    mut enemy_booms: Option<ResMut<Messages<crate::player::EnemyExplosion>>>,
    mut blocks: Query<(
        Entity,
        &mut crate::terrain::FallingBlock,
        &mut Transform,
        Option<&crate::terrain::WideCrate>,
    )>,
    heroes: Query<&Transform, (With<Player>, Without<crate::terrain::FallingBlock>)>,
    mut mooks: Query<
        (Entity, &mut Mook, Option<&MookExtra>, &Transform),
        (
            Without<crate::terrain::FallingBlock>,
            Without<PureEvil>,
            Without<Cage>,
        ),
    >,
    mut evils: Query<
        (Entity, &mut PureEvil, Option<&mut SatanAi>, &Transform),
        (Without<crate::terrain::FallingBlock>, Without<Mook>),
    >,
    mut cages: Query<
        (&mut Cage, &Transform, &mut Visibility),
        (
            Without<crate::terrain::FallingBlock>,
            Without<Mook>,
            Without<PureEvil>,
            Without<Rescue>,
        ),
    >,
    mut rescues: Query<&mut Rescue>,
) {
    if fb.cutscene.as_deref().is_some_and(|c| c.active)
        || fb.fail.as_deref().is_some_and(|f| f.active)
    {
        return;
    }
    let row_of = |y: f32| ((y + TILE * 0.5) / TILE).floor() as i32;
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    for (ent, mut block, mut tf, wide) in &mut blocks {
        // `FallingBlock.HitUnits`: a slow one hurts nobody, and neither do boards.
        let strikes = block.vel_y < -40.0 && block.raw != BOARDS;
        block.vel_y = (block.vel_y - BLOCK_GRAVITY * dt).max(-BLOCK_MAX_FALL);
        let from_row = row_of(tf.translation.y);
        tf.translation.y += block.vel_y * dt;
        let tx = row_of(tf.translation.x);
        // A wide crate reaches one column further to the right.
        let extra_cols = i32::from(wide.is_some());
        let extra_half = extra_cols as f32 * TILE * 0.5;
        // The row it has come to a stop in.
        let landed = (row_of(tf.translation.y - TILE * 0.5)..from_row)
            .rev()
            .find(|&row| (tx..=tx + extra_cols).any(|col| grid.is_solid(col, row)))
            .map(|row| row + 1)
            .filter(|&row| block.vel_y <= 0.0 && tf.translation.y <= row as f32 * TILE);
        if let Some(row) = landed {
            tf.translation.y = row as f32 * TILE;
        }
        let pos = tf.translation.truncate() + Vec2::new(extra_half, 0.0);
        let mut struck = false;
        let (drop, reach) = match wide {
            Some(_) => (10.0, Vec2::new(14.0, 6.0)),
            None => (12.0, Vec2::splat(6.0)),
        };
        let is_under = |feet: Vec2, kind: MookKind| {
            unit_in_reach(pos - Vec2::new(0.0, drop), reach, feet, kind.unit_size())
        };
        // Crush alive Mooks underneath into instant bloody gibs!
        for (me, mut mook, extra, mtf) in mooks.iter_mut().filter(|_| strikes) {
            if !mook.alive {
                continue;
            }
            let who = Victim::of(extra);
            let feet = feet_of(mtf, who.kind.frame_dims().2);
            if is_under(feet, who.kind) {
                struck = true;
                mook.alive = false;
                commands.entity(me).try_despawn();
                commands.entity(mook.gun).try_despawn();
                crush(&mut commands, &mut fb.vfx, who, feet);
                emit_sfx(&mut fb.sfx, Sfx::MookDeath);
                emit_sfx(&mut fb.sfx, Sfx::GibSplat);
            }
        }
        for htf in heroes.iter().filter(|_| strikes) {
            let feet = feet_of(htf, SPRITE_OFFSET_Y);
            if is_under(feet, MookKind::Regular) {
                struck = true;
                // The small crates only break on him (`CrateBlock.HitUnits`).
                if block.raw == 12 || wide.is_some() {
                    crate::flame_worm::strike_hero(
                        &mut enemy_booms,
                        feet,
                        crate::flame_worm::CRUSH_DAMAGE,
                    );
                }
            }
        }
        // Crush cages open!
        for (mut cage, ctf, mut vis) in cages.iter_mut().filter(|_| strikes) {
            if !cage.broken && ctf.translation.truncate().distance(pos) <= 20.0 {
                break_cage(&mut commands, &mut cage, &mut vis, &mut rescues);
                emit_sfx(&mut fb.sfx, Sfx::TileBreakWood);
                emit_vfx(
                    &mut fb.vfx,
                    VfxEvent::CageDebris {
                        pos: ctf.translation.truncate(),
                    },
                );
            }
        }
        // Damage Satan on direct overhead bonk!
        for (ee, mut evil, sai, etf) in evils.iter_mut().filter(|_| strikes) {
            if !evil.alive || sai.is_some_and(|s| s.invuln > 0.0) {
                continue;
            }
            if etf.translation.truncate().distance(pos) <= 18.0 {
                evil.health -= 15;
                if evil.health <= 0 {
                    evil.alive = false;
                    commands.entity(ee).try_despawn();
                    emit_sfx(&mut fb.sfx, Sfx::SatanDeath);
                    emit_sfx(&mut fb.sfx, Sfx::GibSplat);
                }
            }
        }

        let is_lost = pos.y < -64.0;
        if let Some(&(mut wide)) = wide {
            // `breakOnHitUnit` and `collapseOnLand` of the flat ones.
            if is_lost || landed.is_some() || (struck && !wide.is_big()) {
                wide.row = landed.unwrap_or(0).max(0) as usize;
                if !(landed.is_some() && wide.is_big() && grid.stand_crate(wide)) {
                    grid.shatter_crate(wide);
                    grid.wreck_fallen(block.home, block.raw);
                }
                if let Some(d) = fb.dirty.as_deref_mut() {
                    d.0 = true;
                }
                emit_sfx(&mut fb.sfx, Sfx::TileBreakStone);
                commands.entity(ent).try_despawn();
            }
            continue;
        }
        if let Some(row) = landed
            && block.raw == 12
        {
            emit_sfx(&mut fb.sfx, Sfx::SlabHit);
            if block.vel_y < -BLOCK_BOUNCE {
                // `FallingBlock.Bounce`.
                block.vel_y *= -0.25;
                if let Some(shake) = fb.shake.as_deref_mut() {
                    shake.add(0.2);
                }
                continue;
            }
            // `FallingBlock.Land`.
            let (col, row) = (tx as usize, row as usize);
            if let Some(cell) = grid.cells.get_mut(row).and_then(|cells| cells.get_mut(col)) {
                *cell = 12;
            }
            if let Some(hp) = fb.terrain_hp.as_deref_mut() {
                crate::terrain::damage_terrain_cell(&mut grid, hp, col, row - 1, 1);
            }
            if let Some(d) = fb.dirty.as_deref_mut() {
                d.0 = true;
            }
            commands.entity(ent).try_despawn();
            continue;
        }
        // `CrateBlock.HitUnits` breaks the crate.
        if is_lost || landed.is_some() || (struck && block.raw != 12) {
            grid.wreck_fallen(block.home, block.raw);
            if is_roof(block.raw) || block.raw == BOARDS {
                if let Some(row) = landed {
                    // `RoofBlock.Land`.
                    grid.disturb(tx, row - 1);
                    if let Some(shake) = fb.shake.as_deref_mut() {
                        shake.add(if block.vel_y < -BLOCK_BOUNCE {
                            0.2
                        } else {
                            roofs::weight(block.raw)
                        });
                    }
                }
                roofs::break_up(&mut fb.sfx, &mut fb.vfx, block.raw, pos);
                commands.entity(ent).try_despawn();
                continue;
            }
            let wood = block.raw == 18;
            emit_sfx(
                &mut fb.sfx,
                if wood {
                    Sfx::TileBreakWood
                } else {
                    Sfx::TileBreakStone
                },
            );
            emit_vfx(
                &mut fb.vfx,
                VfxEvent::TileChip {
                    pos,
                    wood,
                    count: 4,
                },
            );
            if wood && block.variant == crate::terrain::AMMO_CRATE {
                grid.spilled.push(pos);
            }
            commands.entity(ent).try_despawn();
        }
    }
}

#[derive(SystemParam)]
pub struct RollingBarrelEnv<'w> {
    pub grid: ResMut<'w, TerrainGrid>,
    pub terrain_hp: Option<ResMut<'w, crate::terrain::TerrainHealth>>,
    pub dirty: Option<ResMut<'w, crate::terrain::TerrainDirty>>,
    pub push_state: ResMut<'w, crate::terrain::BarrelPushState>,
    pub terrain_art: Option<Res<'w, L1TerrainSprites>>,
    pub sprites: Option<Res<'w, DoodadSprites>>,
    pub shake: Option<ResMut<'w, crate::vfx::CameraShake>>,
    pub sfx: Option<ResMut<'w, Messages<Sfx>>>,
    pub vfx: Option<ResMut<'w, Messages<VfxEvent>>>,
}

/// A loose barrel that is hit or lands.
fn blow_up_barrel(commands: &mut Commands, barrel: Entity, variant: usize, pos: Vec2) {
    let blast = crate::player::BarrelExplosion { variant };
    commands.entity(barrel).try_despawn();
    commands.spawn((blast, Transform::from_translation(pos.extend(0.0))));
}

/// Pushable, rolling, ladder-falling, impact-exploding barrels, and crates
/// (`BarrelBlock.cs:145-153`, `FallingBlock.cs:270-315, 985-1200`).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_rolling_barrels(
    mut commands: Commands,
    time: Res<Time>,
    clock: EnemyClock,
    input: Option<Res<crate::input::PlayerInput>>,
    mut env: RollingBarrelEnv,
    mut z_seq: Local<u32>,
    player_q: Query<
        (
            &Player,
            &Transform,
            Option<&PlayerIntro>,
            Option<&PlayerLife>,
        ),
        (
            Without<crate::terrain::RollingBarrel>,
            Without<Mook>,
            Without<Bullet>,
        ),
    >,
    mut barrels: Query<
        (Entity, &mut crate::terrain::RollingBarrel, &mut Transform),
        (Without<Player>, Without<Mook>, Without<Bullet>),
    >,
    mut mooks: Query<
        (Entity, &mut Mook, Option<&mut MookExtra>, &Transform),
        (
            Without<crate::terrain::RollingBarrel>,
            Without<Player>,
            Without<Bullet>,
        ),
    >,
    bullets: Query<
        (Entity, &Transform),
        (
            With<Bullet>,
            Without<crate::terrain::RollingBarrel>,
            Without<Player>,
            Without<Mook>,
        ),
    >,
) {
    if clock.cutscene.is_some_and(|c| c.active)
        || clock.fail.is_some_and(|f| f.active)
        || clock.hitstop.is_some_and(|h| h.active())
    {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.0334);

    // Track cells occupied by active rolling/falling barrels so two barrels
    // never roll into the same tile.
    let mut occupied: Vec<(usize, usize)> = Vec::new();
    for (_, b, tf) in &barrels {
        match b.phase {
            crate::terrain::BarrelPhase::Rolling => {
                occupied.push((b.start_col, b.row));
                let dc = b.start_col as i32 + b.roll_dir;
                if dc >= 0 {
                    occupied.push((dc as usize, b.row));
                }
            }
            crate::terrain::BarrelPhase::Falling | crate::terrain::BarrelPhase::Landed => {
                let cx = ((tf.translation.x + TILE * 0.5) / TILE).floor() as i32;
                let cy = ((tf.translation.y + TILE * 0.5) / TILE).floor() as i32;
                if cx >= 0 && cy >= 0 {
                    occupied.push((cx as usize, cy as usize));
                }
            }
        }
    }

    // 1. Pushing (`TestVanDammeAnim.cs:8282`, `FallingBlock.Push`):
    let mut pushed_this_frame = false;
    if let Some(inp) = input.as_deref()
        && inp.move_x.abs() > 0.1
        && let Ok((player, ptf, intro, life)) = player_q.single()
        && !intro.is_some_and(|i| i.pending)
        && !life.is_some_and(|l| l.dead)
        && (player.grounded || player.on_ladder)
    {
        let push_dir: i32 = if inp.move_x > 0.0 { 1 } else { -1 };
        let feet = feet_of(ptf, SPRITE_OFFSET_Y);
        let probe_x = feet.x + push_dir as f32 * (crate::player::TERRAIN_HALF.x + 3.0);
        let probe_y = feet.y + 8.0;
        let tx = ((probe_x + TILE * 0.5) / TILE).floor() as i32;
        let ty = ((probe_y + TILE * 0.5) / TILE).floor() as i32;
        if tx >= 0 && ty >= 0 && (tx as usize) < env.grid.width && (ty as usize) < env.grid.height {
            let cell = (tx as usize, ty as usize);
            let (col, row) = env.grid.tank_under(tx, ty).unwrap_or(cell);
            let raw = env.grid.cells[row][col];
            let dest_col_i = col as i32 + push_dir;
            let pushable = match raw {
                16 | 17 => !env.grid.lit_barrels.contains_key(&(col, row)),
                18 => env.grid.crate_at(col, row).is_none(),
                _ => false,
            };
            if pushable
                && dest_col_i >= 0
                && (dest_col_i as usize) < env.grid.width
                && !env.grid.is_solid(dest_col_i, row as i32)
                && !occupied.contains(&(dest_col_i as usize, row))
            {
                pushed_this_frame = true;
                if env.push_state.cell != Some((col, row)) {
                    env.push_state.cell = Some((col, row));
                    env.push_state.force = 0.0;
                }
                env.push_state.force += push_dir as f32 * dt;
                if env.push_state.force.abs() >= 0.10 {
                    let crate::terrain::Rolled { variant, turns } = env.grid.roll_cell(col, row);
                    if let Some(hp) = env.terrain_hp.as_deref_mut()
                        && row < hp.height
                        && col < hp.width
                    {
                        hp.hp[row][col] = 0;
                    }
                    if let Some(d) = env.dirty.as_deref_mut() {
                        d.0 = true;
                    }
                    let start_pos = Vec2::new(col as f32 * TILE, row as f32 * TILE);
                    let dir_f = push_dir as f32;
                    let pivot = Vec2::new(start_pos.x + 8.0 * dir_f, start_pos.y - 8.0);
                    *z_seq = z_seq.wrapping_add(1);
                    crate::terrain::spawn_rolling_barrel(
                        &mut commands,
                        env.terrain_art.as_deref(),
                        crate::terrain::RollingBarrel {
                            raw,
                            variant,
                            turns,
                            phase: crate::terrain::BarrelPhase::Rolling,
                            z_angle: 0.0,
                            z_angle_vel: -420.0 * dir_f,
                            z_angle_target: -90.0 * dir_f,
                            pivot,
                            start_pos,
                            start_col: col,
                            row,
                            roll_dir: push_dir,
                            rolled_onto_units: false,
                            vel_y: 0.0,
                            fuse: None,
                        },
                        start_pos,
                        *z_seq,
                    );
                    env.push_state.force = 0.0;
                    env.push_state.cell = None;
                }
            }
        }
    }
    if !pushed_this_frame {
        let decay = 0.3 * dt;
        if env.push_state.force.abs() <= decay {
            env.push_state.force = 0.0;
            env.push_state.cell = None;
        } else {
            env.push_state.force -= env.push_state.force.signum() * decay;
        }
    }

    // 2. Step rolling / falling barrels and check mid-air bullet hits:
    let mut consumed_bullets: Vec<Entity> = Vec::new();
    for (ent, mut b, mut tf) in &mut barrels {
        let cur_pos = tf.translation.truncate();
        if let Some(fuse) = &mut b.fuse {
            let before = *fuse;
            *fuse -= dt;
            if *fuse <= 0.0 {
                commands.entity(ent).try_despawn();
                launch_propane(&mut commands, env.sprites.as_deref(), cur_pos, b.turns);
                emit_sfx(&mut env.sfx, Sfx::Rocket);
                continue;
            }
            if (before / 0.0667).floor() != (*fuse / 0.0667).floor() {
                emit_vfx(&mut env.vfx, VfxEvent::BarrelSparks { pos: cur_pos });
            }
        }
        if let Some((be, _)) = bullets.iter().find(|(be, btf)| {
            !consumed_bullets.contains(be)
                && (btf.translation.x - cur_pos.x).abs() <= 10.0
                && (btf.translation.y - cur_pos.y).abs() <= 10.0
        }) {
            consumed_bullets.push(be);
            commands.entity(be).try_despawn();
            // `PropaneBlock` only burns when hit (`BarrelBlock.DamageInternal`).
            if let Some(fuse) = crate::terrain::propane_fuse(b.raw) {
                b.fuse.get_or_insert(fuse);
            } else if b.raw == 18 {
                emit_sfx(&mut env.sfx, Sfx::TileBreakWood);
                emit_vfx(&mut env.vfx, VfxEvent::WoodDebris { pos: cur_pos });
                if b.variant == crate::terrain::AMMO_CRATE {
                    env.grid.spilled.push(cur_pos);
                }
                commands.entity(ent).try_despawn();
                continue;
            } else {
                blow_up_barrel(&mut commands, ent, b.variant, cur_pos);
                continue;
            }
        }

        match b.phase {
            crate::terrain::BarrelPhase::Rolling => {
                let dir = b.roll_dir as f32;
                b.z_angle += b.z_angle_vel * dt;
                if (b.z_angle_target - b.z_angle).abs() > 55.0 {
                    b.z_angle_vel -= 120.0 * dir * dt;
                } else {
                    b.z_angle_vel -= 1200.0 * dir * dt;
                    if !b.rolled_onto_units {
                        b.rolled_onto_units = true;
                        let dest_center = Vec2::new(
                            (b.start_col as i32 + b.roll_dir) as f32 * TILE,
                            b.row as f32 * TILE,
                        );
                        for (me, mut mook, mut extra, mtf) in &mut mooks {
                            if !mook.alive {
                                continue;
                            }
                            let mfeet = feet_of(mtf, SPRITE_OFFSET_Y);
                            let mcenter = mfeet + Vec2::new(0.0, 9.0);
                            if (mcenter.x - dest_center.x).abs() <= 14.0
                                && (mcenter.y - dest_center.y).abs() <= 16.0
                            {
                                let mut survived = false;
                                if let Some(ex) = extra.as_deref_mut()
                                    && ex.hp > 5
                                {
                                    ex.hp -= 5;
                                    survived = true;
                                }
                                if survived {
                                    mook.vel.x = dir * 180.0;
                                    mook.vel.y = 120.0;
                                    emit_sfx(&mut env.sfx, Sfx::GibSplat);
                                } else {
                                    mook.alive = false;
                                    if let Some(para) =
                                        extra.as_deref_mut().and_then(|e| e.parachute.take())
                                    {
                                        commands.entity(para).try_despawn();
                                    }
                                    commands.entity(me).try_despawn();
                                    commands.entity(mook.gun).try_despawn();
                                    let who = Victim::of(extra.as_deref());
                                    let hp = extra.as_deref().map_or(1, |ex| ex.hp);
                                    let vel = Vec2::new(dir * 120.0, 60.0);
                                    spawn_mook_corpse(
                                        &mut commands,
                                        env.sprites.as_deref(),
                                        mtf.translation.truncate(),
                                        vel,
                                        mook.facing,
                                        who,
                                        Some(hp - 5),
                                    );
                                    gore::bleed(&mut env.vfx, who.kind, mfeet, vel);
                                    emit_sfx(&mut env.sfx, who.kind.voice(Sfx::MookDeath));
                                    emit_sfx(&mut env.sfx, Sfx::GibSplat);
                                }
                            }
                        }
                    }
                }
                let rad = b.z_angle.to_radians();
                let rot = Quat::from_rotation_z(rad);
                let offset = (rot * (b.start_pos - b.pivot).extend(0.0)).truncate();
                tf.translation.x = b.pivot.x + offset.x;
                tf.translation.y = b.pivot.y + offset.y;
                tf.rotation = rot * crate::terrain::quarter_turns(b.turns);

                let finished = if b.roll_dir > 0 {
                    b.z_angle <= b.z_angle_target
                } else {
                    b.z_angle >= b.z_angle_target
                };
                if finished {
                    let new_col = (b.start_col as i32 + b.roll_dir) as usize;
                    let row = b.row;
                    b.turns -= b.roll_dir;
                    // `PropaneBlock.FinishRoll` lights the tank.
                    b.fuse = b.fuse.or(crate::terrain::propane_fuse(b.raw));
                    // The far end of a lying tank holds it as well.
                    let far_col = (new_col as i32 + b.far_end()).max(0) as usize;
                    if [new_col, far_col]
                        .iter()
                        .any(|&col| crate::terrain::is_barrel_supported(&env.grid, col, row))
                    {
                        env.grid.cells[row][new_col] = b.raw;
                        env.grid.rolled.insert(
                            (new_col, row),
                            crate::terrain::Rolled {
                                variant: b.variant,
                                turns: b.turns,
                            },
                        );
                        if let Some(fuse) = b.fuse {
                            env.grid.lit_barrels.insert((new_col, row), fuse);
                        }
                        if let Some(hp) = env.terrain_hp.as_deref_mut()
                            && row < hp.height
                            && new_col < hp.width
                        {
                            hp.hp[row][new_col] = env.grid.health_of(b.raw);
                        }
                        if let Some(d) = env.dirty.as_deref_mut() {
                            d.0 = true;
                        }
                        emit_sfx(&mut env.sfx, Sfx::TileBreakStone);
                        if let Some(s) = env.shake.as_deref_mut() {
                            s.add(0.1);
                        }
                        commands.entity(ent).try_despawn();
                    } else {
                        b.phase = crate::terrain::BarrelPhase::Falling;
                        b.vel_y = -100.0;
                        tf.translation.x = new_col as f32 * TILE;
                        tf.translation.y = row as f32 * TILE;
                        tf.rotation = crate::terrain::quarter_turns(b.turns);
                        if b.raw == 18 {
                            commands
                                .entity(ent)
                                .remove::<crate::terrain::RollingBarrel>()
                                .insert(crate::terrain::FallingBlock {
                                    vel_y: b.vel_y,
                                    raw: b.raw,
                                    variant: b.variant,
                                    home: (new_col, row),
                                });
                        }
                    }
                }
            }
            crate::terrain::BarrelPhase::Falling => {
                b.vel_y = (b.vel_y - 1000.0 * dt).max(-1200.0);
                let prev_y = tf.translation.y;
                tf.translation.y += b.vel_y * dt;
                let pos = tf.translation.truncate();

                if b.vel_y < -40.0 {
                    let y_lo = pos.y.min(prev_y) - 8.0;
                    let y_hi = pos.y.max(prev_y) + 8.0;
                    let side = b.far_end() as f32 * TILE * 0.5;
                    for (me, mut mook, mut extra, mtf) in &mut mooks {
                        if !mook.alive {
                            continue;
                        }
                        let mfeet = feet_of(mtf, SPRITE_OFFSET_Y);
                        if (pos.x + side - mfeet.x).abs() <= 13.0 + side.abs()
                            && y_hi >= mfeet.y
                            && y_lo <= mfeet.y + 20.0
                        {
                            mook.alive = false;
                            if let Some(para) =
                                extra.as_deref_mut().and_then(|e| e.parachute.take())
                            {
                                commands.entity(para).try_despawn();
                            }
                            commands.entity(me).try_despawn();
                            commands.entity(mook.gun).try_despawn();
                            let who = Victim::of(extra.as_deref());
                            crush(&mut commands, &mut env.vfx, who, mfeet);
                            emit_sfx(&mut env.sfx, Sfx::MookDeath);
                            emit_sfx(&mut env.sfx, Sfx::GibSplat);
                        }
                    }
                }

                // Check solid non-ladder cell below (ladders `raw == 6` are passed through).
                let tx = ((pos.x + TILE * 0.5) / TILE).floor() as i32;
                let ty_start = ((prev_y - 8.0 + TILE * 0.5) / TILE).floor() as i32;
                let ty_end = ((pos.y - 8.0 + TILE * 0.5) / TILE).floor() as i32;
                let mut hit_floor = pos.y < -44.0;
                let mut land_y = pos.y;
                if !hit_floor {
                    for ty in (ty_end..=ty_start).rev() {
                        let firm = |x| env.grid.is_solid(x, ty) && env.grid.raw(x, ty) != 6;
                        if firm(tx) || firm(tx + b.far_end()) {
                            hit_floor = true;
                            land_y = (ty as f32 * TILE + TILE).max(pos.y);
                            break;
                        }
                    }
                }
                if hit_floor {
                    if let Some(fuse) = crate::terrain::propane_fuse(b.raw) {
                        tf.translation.y = land_y;
                        b.phase = crate::terrain::BarrelPhase::Landed;
                        // Off the map it launches at once.
                        let fuse = if pos.y < -44.0 { 0.0 } else { fuse };
                        b.fuse = Some(b.fuse.unwrap_or(fuse).min(fuse));
                        if let Some(s) = env.shake.as_deref_mut() {
                            s.add(0.2);
                        }
                        continue;
                    }
                    let blast_pos = Vec2::new(pos.x, land_y);
                    blow_up_barrel(&mut commands, ent, b.variant, blast_pos);
                }
            }
            crate::terrain::BarrelPhase::Landed => {}
        }
    }
}

/// `parachhuteFallSpeed`.
const CANOPY_FALL: f32 = -110.0;

/// `Cage.Update` + `Cage.ClampToGround`: when BOTH ground columns beneath a
/// 2x2 cage (`center.x - 8` and `center.x + 8`, bottom `center.y - 16`) are
/// destroyed, a cage that has rested on them falls with gravity (`1000 px/s^2`, terminal `-1200`),
/// carries its Hobro + `SaveMe!` bubble downward, crushes enemies underneath,
/// and shatters open on ground impact to free the Hobro (`Cage.cs:165-200`).
/// Under a parachute it comes down whole.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_falling_cages(
    mut commands: Commands,
    time: Res<Time>,
    cutscene: Option<Res<CutsceneState>>,
    fail: Option<Res<crate::flow::MissionFail>>,
    grid: Res<TerrainGrid>,
    mut shake: Option<ResMut<crate::vfx::CameraShake>>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    canopies: Query<(), With<CageCanopy>>,
    mut cages: Query<
        (
            Entity,
            &mut Cage,
            &mut Transform,
            &mut Visibility,
            Option<&Children>,
        ),
        (
            Without<Rescue>,
            Without<SaveMeBubble>,
            Without<Mook>,
            Without<PureEvil>,
        ),
    >,
    mut rescues: Query<
        (&mut Rescue, &mut Transform),
        (
            Without<Cage>,
            Without<SaveMeBubble>,
            Without<Mook>,
            Without<PureEvil>,
        ),
    >,
    mut bubbles: Query<
        &mut Transform,
        (
            With<SaveMeBubble>,
            Without<Cage>,
            Without<Rescue>,
            Without<Mook>,
            Without<PureEvil>,
        ),
    >,
    mut mooks: Query<
        (Entity, &mut Mook, Option<&MookExtra>, &Transform),
        (
            Without<Cage>,
            Without<Rescue>,
            Without<SaveMeBubble>,
            Without<PureEvil>,
        ),
    >,
    mut evils: Query<
        (Entity, &mut PureEvil, Option<&mut SatanAi>, &Transform),
        (
            Without<Cage>,
            Without<Rescue>,
            Without<SaveMeBubble>,
            Without<Mook>,
        ),
    >,
) {
    if cutscene.is_some_and(|c| c.active) || fail.is_some_and(|f| f.active) {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.0334);

    let find_ground_top = |cx: f32, from_bottom: f32, to_bottom: f32| -> Option<f32> {
        let mut best: Option<f32> = None;
        for probe_x in [cx - 8.0, cx + 8.0] {
            let col = ((probe_x + TILE * 0.5) / TILE).floor() as i32;
            let row_hi = ((from_bottom + 2.0 + TILE * 0.5) / TILE).floor() as i32;
            let row_lo = ((to_bottom - 2.0 + TILE * 0.5) / TILE).floor() as i32;
            for row in (row_lo..=row_hi).rev() {
                if grid.is_solid(col, row) {
                    let top = row as f32 * TILE + TILE * 0.5;
                    if top <= from_bottom + 2.0 && top >= to_bottom - 0.5 {
                        best = Some(best.map_or(top, |b| b.max(top)));
                        break;
                    }
                }
            }
        }
        best
    };

    for (cage_ent, mut cage, mut tf, mut vis, parts) in &mut cages {
        if *vis == Visibility::Hidden {
            continue;
        }
        let mut parts = parts.into_iter().flatten();
        let canopy = parts.find(|&&part| canopies.contains(part)).copied();
        let cx = tf.translation.x;
        let bottom = tf.translation.y - 16.0;

        if !cage.falling {
            let supported = [cx - 8.0, cx + 8.0].iter().any(|&px| {
                let col = ((px + TILE * 0.5) / TILE).floor() as i32;
                let row = ((bottom - 1.5 + TILE * 0.5) / TILE).floor() as i32;
                grid.is_solid(col, row)
            });
            if supported || !cage.rested {
                cage.rested |= supported;
                continue;
            }
            cage.falling = true;
            cage.vel_y = 0.0;
        }

        let max_fall = canopy.map_or(-1200.0, |_| CANOPY_FALL);
        cage.vel_y = (cage.vel_y - 1000.0 * dt).max(max_fall);
        let desired_dy = cage.vel_y * dt;
        let hit_top = find_ground_top(cx, bottom, bottom + desired_dy);
        let actual_dy = match hit_top {
            Some(top) => top - bottom,
            None => desired_dy,
        };
        tf.translation.y += actual_dy;

        // Keep caged Hobro and `SaveMe!` bubble aligned inside the falling cage.
        if let Some(hobro) = cage.hobro
            && let Ok((r, mut rtf)) = rescues.get_mut(hobro)
            && !r.freed
        {
            rtf.translation.y += actual_dy;
        }
        if let Some(bubble) = cage.bubble
            && let Ok(mut btf) = bubbles.get_mut(bubble)
        {
            btf.translation.y += actual_dy;
        }

        let pos = tf.translation.truncate();
        // Crush alive Mooks underneath the falling cage!
        for (me, mut mook, extra, mtf) in &mut mooks {
            if !mook.alive {
                continue;
            }
            let mpos = mtf.translation.truncate();
            if (pos.x - mpos.x).abs() <= 18.0 && (pos.y - mpos.y).abs() <= 18.0 {
                mook.alive = false;
                commands.entity(mook.gun).try_despawn();
                commands.entity(me).try_despawn();
                let who = Victim::of(extra);
                let feet = feet_of(mtf, who.kind.frame_dims().2);
                crush(&mut commands, &mut vfx, who, feet);
                emit_sfx(&mut sfx, Sfx::MookDeath);
                emit_sfx(&mut sfx, Sfx::GibSplat);
            }
        }
        // Bonk Satan if a cage drops on his head!
        for (ee, mut evil, sai, etf) in &mut evils {
            if !evil.alive || sai.is_some_and(|s| s.invuln > 0.0) {
                continue;
            }
            if etf.translation.truncate().distance(pos) <= 22.0 {
                evil.health -= 20;
                if evil.health <= 0 {
                    evil.alive = false;
                    commands.entity(ee).try_despawn();
                    emit_sfx(&mut sfx, Sfx::SatanDeath);
                    emit_sfx(&mut sfx, Sfx::GibSplat);
                }
            }
        }

        if hit_top.is_some() {
            cage.falling = false;
            cage.vel_y = 0.0;
            if let Some(sh) = shake.as_deref_mut() {
                sh.add(0.22);
            }
            emit_sfx(&mut sfx, Sfx::TileBreakWood);
            if let Some(canopy) = canopy {
                commands.entity(canopy).try_despawn();
                continue;
            }
            emit_vfx(&mut vfx, VfxEvent::CageDebris { pos });
            // `Cage.Update` (line 190): non-parachuted cage shatters open on
            // impact, freeing the Hobro inside!
            cage.broken = true;
            *vis = Visibility::Hidden;
            if let Some(bubble) = cage.bubble.take() {
                commands.entity(bubble).try_despawn();
            }
            if let Some(hobro) = cage.hobro
                && let Ok((mut r, _)) = rescues.get_mut(hobro)
            {
                r.freed = true;
            }
        } else if tf.translation.y < -64.0 {
            if let Some(bubble) = cage.bubble.take() {
                commands.entity(bubble).try_despawn();
            }
            if let Some(hobro) = cage.hobro.take() {
                commands.entity(hobro).try_despawn();
            }
            commands.entity(cage_ent).try_despawn();
        }
    }
}

/// Steps [`FirePatch`] ground fires: emits flames, ignites Mooks into burning
/// panic, burns through wooden bridges/crates, and spreads to neighbor tiles.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_fire_patches(
    mut commands: Commands,
    time: Res<Time>,
    cutscene: Option<Res<CutsceneState>>,
    fail: Option<Res<crate::flow::MissionFail>>,
    mut grid: ResMut<TerrainGrid>,
    mut terrain_hp: Option<ResMut<crate::terrain::TerrainHealth>>,
    mut dirty: Option<ResMut<crate::terrain::TerrainDirty>>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mut patches: Query<(Entity, &mut FirePatch, &mut Transform)>,
    mut mooks: Query<(&mut Mook, Option<&mut MookExtra>, &Transform), Without<FirePatch>>,
) {
    if cutscene.is_some_and(|c| c.active) || fail.is_some_and(|f| f.active) {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    let active_count = patches.iter().count();
    let mut occupied_cols: Vec<(i32, i32)> = patches
        .iter()
        .map(|(_, _, tf)| {
            (
                ((tf.translation.x + TILE * 0.5) / TILE).floor() as i32,
                ((tf.translation.y + TILE * 0.5) / TILE).floor() as i32,
            )
        })
        .collect();
    let mut to_spawn: Vec<(Vec2, u8)> = Vec::new();

    for (ent, mut fp, mut tf) in &mut patches {
        fp.life -= dt;
        if fp.life <= 0.0 {
            commands.entity(ent).try_despawn();
            continue;
        }
        let col = ((tf.translation.x + TILE * 0.5) / TILE).floor() as i32;
        let start_row = ((tf.translation.y + TILE * 0.5) / TILE).floor() as i32;
        // Snap onto the top of a supporting solid tile within 2 cells below.
        let mut floor_row = None;
        for dy in 0..=2 {
            let r = start_row - dy;
            if grid.is_solid(col, r) && !grid.is_solid(col, r + 1) {
                floor_row = Some(r);
                break;
            }
        }
        let Some(row) = floor_row else {
            commands.entity(ent).try_despawn();
            continue;
        };
        let surface_pos = Vec2::new(col as f32 * TILE, row as f32 * TILE + TILE * 0.5 + 3.0);
        tf.translation.x = surface_pos.x;
        tf.translation.y = surface_pos.y;

        fp.fx_tick -= dt;
        if fp.fx_tick <= 0.0 {
            fp.fx_tick = 0.18;
            emit_vfx(&mut vfx, VfxEvent::FlamePuff { pos: surface_pos });
        }

        fp.damage_tick -= dt;
        if fp.damage_tick <= 0.0 {
            fp.damage_tick = 0.28;
            // Ignite Mooks stepping through fire!
            for (mook, mut extra, mtf) in &mut mooks {
                if !mook.alive {
                    continue;
                }
                if mtf.translation.truncate().distance(surface_pos) <= 18.0
                    && let Some(ex) = extra.as_deref_mut()
                {
                    let was_burning = ex.burning > 0.0;
                    ex.burning = ex.burning.max(2.2);
                    ex.panic = ex.panic.max(2.0);
                    if ex.panic_dir == 0.0 {
                        ex.panic_dir = if mook.facing >= 0.0 { 1.0 } else { -1.0 };
                    }
                    if !was_burning {
                        emit_sfx(&mut sfx, ex.kind.voice(Sfx::MookPanic));
                    }
                }
            }
            // Slowly burn through wooden bridges and crates underneath!
            let raw = grid.raw(col, row);
            if matches!(raw, 4 | 18)
                && let Some(hp) = terrain_hp.as_deref_mut()
                && col >= 0
                && row >= 0
            {
                let (ux, uy) = (col as usize, row as usize);
                if let crate::terrain::CellDamageResult::Destroyed(_) =
                    crate::terrain::damage_terrain_cell(&mut grid, hp, ux, uy, 1)
                {
                    if let Some(d) = dirty.as_deref_mut() {
                        d.0 = true;
                    }
                    emit_sfx(&mut sfx, Sfx::TileBreakWood);
                }
            }
        }

        // Spread fire to adjacent flammable grass/wood/bridge tiles!
        if fp.spread_left > 0 {
            fp.spread_timer -= dt;
            if fp.spread_timer <= 0.0 {
                fp.spread_timer = 0.70;
                for dc in [-1_i32, 1] {
                    if active_count + to_spawn.len() >= 14 {
                        break;
                    }
                    let nc = col + dc;
                    if matches!(grid.raw(nc, row), 1 | 4 | 18 | 43)
                        && !grid.is_solid(nc, row + 1)
                        && !occupied_cols.contains(&(nc, row))
                    {
                        occupied_cols.push((nc, row));
                        to_spawn.push((
                            Vec2::new(nc as f32 * TILE, row as f32 * TILE + TILE * 0.5 + 3.0),
                            fp.spread_left - 1,
                        ));
                    }
                }
                fp.spread_left = 0;
            }
        }
    }

    for (pos, spread) in to_spawn {
        commands.spawn((
            FirePatch::new(2.2, spread),
            Transform::from_xyz(pos.x, pos.y, 0.0),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets::local_assets_dir;
    use crate::level::parse_level;
    use crate::player::{Action, Bullet};
    use std::time::Duration;

    fn real_level() -> Option<LevelData> {
        let path = local_assets_dir().join("levels/level1a.full");
        let text = std::fs::read_to_string(&path).ok()?;
        Some(parse_level(&text).expect("level1a parses"))
    }

    fn spawn_world(level: LevelData) -> App {
        let root = local_assets_dir();
        let mut images = Assets::<Image>::default();
        let terrain = L1TerrainSprites::load(&root, &mut images);
        let doodads = DoodadSprites::load(&root, &mut images);
        let render = doodads.clone();
        let grid = TerrainGrid::from_level(&level);
        let spawn_grid = grid.clone();
        let mut app = App::new();
        app.add_message::<crate::player::Explosion>();
        app.add_message::<crate::player::FlashStun>();
        app.insert_resource(crate::terrain::TerrainDirty::default());
        app.insert_resource(images);
        app.insert_resource(Time::<()>::default());
        app.insert_resource(grid);
        app.insert_resource(doodads);
        app.add_systems(Startup, move |mut commands: Commands| {
            spawn_doodads(&mut commands, &render, &terrain, &spawn_grid, &level);
        });
        app.update();
        app
    }

    fn advance_app(app: &mut App) {
        app.add_systems(
            Update,
            (|mut time: ResMut<Time>| {
                time.advance_by(Duration::from_secs_f64(1.0 / 60.0));
            })
            .before(update_checkpoints),
        );
    }

    fn count<T: Component>(app: &mut App) -> usize {
        let mut q = app.world_mut().query::<&T>();
        q.iter(app.world()).count()
    }

    fn test_player(pos: Vec2) -> (Player, Transform) {
        (
            Player {
                spawn: Vec2::ZERO,
                vel: Vec2::ZERO,
                facing: 1.0,
                grounded: false,
                ducking: false,
                on_ladder: false,
                wall_dir: 0,
                action: Action::Idle,
                frame: 0,
                frame_counter: 0.0,
                frame_rate: 0.0667,
                coyote: 0.0,
                jump_buffer: 0.0,
                jump_hold: 0.0,
                fire_counter: 0.0,
                was_fire: false,
                gun_frame: 0,
                gun_counter: 0.0,
                knife_hand: 0,
                last_knife_stab_y: 0.0,
                special_ammo: 6,
                using_special: false,
                special_thrown: false,
            },
            Transform::from_xyz(pos.x, pos.y + SPRITE_OFFSET_Y, 0.0),
        )
    }

    #[test]
    fn real_level1a_spawns_all_gameplay_doodads() {
        let Some(level) = real_level() else {
            return;
        };
        let mut app = spawn_world(level);
        assert_eq!(count::<Cage>(&mut app), 2, "two cages");
        assert_eq!(count::<SaveMeBubble>(&mut app), 2, "two SaveMe bubbles");
        assert_eq!(count::<Checkpoint>(&mut app), 3, "three checkpoints");
        assert_eq!(count::<CheckpointFlag>(&mut app), 3, "three flags");
        assert_eq!(count::<PureEvil>(&mut app), 1, "one PureEvil (Satan)");
        assert_eq!(count::<Mook>(&mut app), 4, "four mooks");
        assert_eq!(count::<MookGun>(&mut app), 4, "four mook guns");
    }

    #[test]
    fn shooting_breaks_cage_through_real_player_fire() {
        let Some(level) = real_level() else {
            return;
        };
        let mut app = spawn_world(level);
        let (player, tf) = test_player(Vec2::new(760.0, 280.0));
        app.world_mut().spawn((player, tf, Sprite::default()));
        app.insert_resource(crate::input::PlayerInput::default());
        app.insert_resource(ButtonInput::<KeyCode>::default());
        app.insert_resource(ButtonInput::<MouseButton>::default());
        app.insert_resource(crate::assets::PlayerSprites {
            body: Handle::default(),
            gun: Handle::default(),
            alt_body: None,
            alt_gun: None,
            extra: Vec::new(),
            projectile: Some(Handle::default()),
            special: None,
            alt_special: None,
            indicator: Handle::default(),
            grenade: Handle::default(),
        });
        app.add_systems(
            Update,
            (
                |mut time: ResMut<Time>| {
                    time.advance_by(Duration::from_secs_f64(1.0 / 60.0));
                },
                crate::input::read_player_input,
                crate::player::update_player,
                resolve_doodad_hits,
                crate::player::update_bullets,
            )
                .chain(),
        );
        for _ in 0..30 {
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .press(KeyCode::KeyZ);
            app.update();
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .clear_just_pressed(KeyCode::KeyZ);
        }
        let (broken_count, hidden) = {
            let mut q = app.world_mut().query::<(&Cage, &Visibility)>();
            q.iter(app.world()).fold((0, false), |(n, h), (c, v)| {
                (
                    n + usize::from(c.broken),
                    h || (c.broken && *v == Visibility::Hidden),
                )
            })
        };
        assert_eq!(broken_count, 1, "holding Z must shoot and break the cage");
        assert!(
            hidden,
            "destroyed cage bars disappear like Block.SetCollapsedVisuals"
        );
    }

    #[test]
    fn pure_evil_stands_on_ground_with_prefab_32px_sprite() {
        let Some(level) = real_level() else {
            return;
        };
        let mut app = spawn_world(level);
        let (y, size) = {
            let mut q = app.world_mut().query::<(&PureEvil, &Transform, &Sprite)>();
            let (_, tf, sprite) = q.single(app.world()).unwrap();
            (tf.translation.y, sprite.custom_size)
        };
        let expected_ground = {
            let grid = app.world().resource::<TerrainGrid>();
            ground_top_at(grid, Vec2::new(50.0 * TILE, 27.0 * TILE))
        };
        assert_eq!(size, Some(Vec2::splat(32.0)), "original SpriteSM 32x32");
        assert_eq!(
            y,
            expected_ground + SPRITE_OFFSET_Y,
            "Satan::Start snaps to CalculateGroundHeight (ground={expected_ground})"
        );
    }

    #[test]
    fn checkpoint_activates_and_plays_flag_raise() {
        let Some(level) = real_level() else {
            return;
        };
        let mut app = spawn_world(level);
        // Checkpoint at doodad (27, 22) = world (432, 352); feet on the ground.
        let cp_cell = Vec2::new(27.0 * TILE, 22.0 * TILE);
        let (player, tf) = test_player(Vec2::new(cp_cell.x, cp_cell.y - 8.0));
        let player_entity = app.world_mut().spawn((player, tf, Sprite::default())).id();
        advance_app(&mut app);
        app.add_systems(
            Update,
            (update_checkpoints, update_checkpoint_flags).chain(),
        );
        app.update();

        let mut cp_q = app.world_mut().query::<&Checkpoint>();
        let cp = cp_q.iter(app.world()).find(|c| c.cell == cp_cell).unwrap();
        assert!(cp.activated, "checkpoint activated on proximity");
        let flag = cp.flag;
        let mut flag_q = app.world_mut().query::<(&Visibility, &Transform)>();
        let (vis, before) = flag_q.get(app.world(), flag).unwrap();
        assert_eq!(*vis, Visibility::Inherited, "flag becomes visible");
        let before_y = before.translation.y;
        let mut player_q = app.world_mut().query::<&Player>();
        assert_eq!(
            player_q.get(app.world(), player_entity).unwrap().spawn,
            cp_cell + Vec2::new(8.0, 16.0)
        );

        for _ in 0..30 {
            app.update();
        }
        let (_, after) = flag_q.get(app.world(), flag).unwrap();
        assert!(
            after.translation.y > before_y + 20.0,
            "flag rises (before={before_y}, after={})",
            after.translation.y
        );
    }

    #[test]
    fn bullets_break_cages_and_kill_mooks_and_pure_evil() {
        let Some(level) = real_level() else {
            return;
        };
        let mut app = spawn_world(level);
        let cage_pos = {
            let mut q = app.world_mut().query::<(&Cage, &Transform)>();
            q.iter(app.world())
                .next()
                .map(|(_, tf)| tf.translation.truncate())
                .unwrap()
        };
        let mook_positions: Vec<Vec2> = {
            let mut q = app.world_mut().query::<(&Mook, &Transform)>();
            q.iter(app.world())
                .map(|(_, tf)| tf.translation.truncate())
                .collect()
        };
        let evil_pos = {
            let mut q = app.world_mut().query::<(&PureEvil, &Transform)>();
            q.iter(app.world())
                .next()
                .map(|(_, tf)| tf.translation.truncate())
                .unwrap()
        };
        let final_cp_cell = Vec2::new(49.0 * TILE, 27.0 * TILE);
        let (player, tf) = test_player(Vec2::new(final_cp_cell.x, final_cp_cell.y - 8.0));
        app.world_mut().spawn((player, tf, Sprite::default()));
        advance_app(&mut app);
        app.add_systems(
            Update,
            (
                resolve_doodad_hits,
                update_checkpoints,
                update_checkpoint_flags,
            )
                .chain(),
        );

        // Final checkpoint is blocked by Satan while he is alive.
        app.update();
        {
            let mut q = app.world_mut().query::<&Checkpoint>();
            let cp = q
                .iter(app.world())
                .find(|c| c.cell == final_cp_cell)
                .unwrap();
            assert!(!cp.activated, "checkpoint blocked by Satan");
        }

        let spawn_bullet = |app: &mut App, pos: Vec2| {
            app.world_mut().spawn((
                Bullet {
                    vel: Vec2::ZERO,
                    life: 1.0,
                    anim_time: 0.0,
                    def: crate::assets::bro_defs::ProjectileDef {
                        damage: 3,
                        ..crate::assets::bro_defs::BROS[0].projectile
                    },
                    pierce_left: 1,
                    hit_cooldown: 0.0,
                },
                Transform::from_xyz(pos.x, pos.y, 0.0),
            ));
        };

        spawn_bullet(&mut app, cage_pos);
        app.update();
        {
            let mut q = app.world_mut().query::<&Cage>();
            assert!(q.iter(app.world()).filter(|c| c.broken).count() == 1);
        }

        // Below the head.
        let breast = Vec2::new(0.0, 7.0 - SPRITE_OFFSET_Y);
        spawn_bullet(&mut app, mook_positions[0] + breast);
        app.update();
        assert_eq!(count::<Mook>(&mut app), 3, "bullet kills one mook");
        for pos in &mook_positions[1..] {
            spawn_bullet(&mut app, *pos + breast);
            app.update();
        }
        assert_eq!(count::<Mook>(&mut app), 0, "all mooks killed");

        for _ in 0..3 {
            spawn_bullet(&mut app, evil_pos);
            app.update();
        }
        assert!(
            app.world_mut()
                .query::<&PureEvil>()
                .iter(app.world())
                .all(|e| !e.alive),
            "3 rifle bullets kill PureEvil (Satan)"
        );
        app.update();
        {
            let mut q = app.world_mut().query::<&Checkpoint>();
            let cp = q
                .iter(app.world())
                .find(|c| c.cell == final_cp_cell)
                .unwrap();
            assert!(
                cp.activated,
                "checkpoint unlocks immediately after Satan dies"
            );
        }
    }
    #[test]
    fn enemy_bullet_marks_hero_dead_unless_invulnerable() {
        use crate::player::PlayerLife;
        let Some(level) = real_level() else {
            return;
        };
        let grid = TerrainGrid::from_level(&level);
        let feet = Vec2::new(
            level.spawn_tile.0 as f32 * TILE,
            level.spawn_tile.1 as f32 * TILE,
        );
        let mut app = App::new();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(grid);
        let (player, tf) = test_player(feet);
        let player_e = app
            .world_mut()
            .spawn((player, tf, Sprite::default(), PlayerLife::default()))
            .id();
        let bullet = app
            .world_mut()
            .spawn((
                EnemyBullet {
                    vel: Vec2::ZERO,
                    life: 1.0,
                },
                Transform::from_xyz(feet.x, feet.y + 9.5, 0.0),
                Sprite::default(),
            ))
            .id();
        app.add_systems(
            Update,
            (
                |mut time: ResMut<Time>| {
                    time.advance_by(Duration::from_secs_f64(1.0 / 60.0));
                },
                update_enemy_bullets,
            )
                .chain(),
        );
        app.update();
        let life = app.world().entity(player_e).get::<PlayerLife>().unwrap();
        assert!(life.dead, "enemy bullet kills the hero");
        assert!((life.timer - 1.8).abs() < 0.001);
        assert!(app.world().get_entity(bullet).is_err(), "bullet despawns");

        // While invulnerable after respawn the hit is ignored.
        {
            let mut life = app.world_mut().entity_mut(player_e);
            let mut life = life.get_mut::<PlayerLife>().unwrap();
            life.dead = false;
            life.invuln = 0.5;
        }
        app.world_mut().spawn((
            EnemyBullet {
                vel: Vec2::ZERO,
                life: 1.0,
            },
            Transform::from_xyz(feet.x, feet.y + 9.5, 0.0),
            Sprite::default(),
        ));
        app.update();
        assert!(
            !app.world()
                .entity(player_e)
                .get::<PlayerLife>()
                .unwrap()
                .dead
        );
    }

    #[test]
    fn hero_death_delays_respawn_decrements_lives_and_swaps_bro() {
        use crate::assets::HudSprites;
        use crate::cutscene::{CutsceneQueue, SeenIntros};
        use crate::flow::MissionFail;
        use crate::hud::HudAvatar;
        use crate::player::{Action, ActiveBroDef, GunVisual, PlayerLife};
        let root = local_assets_dir();
        if !root.join("bros/1_body.rgba").exists() || !root.join("props/avatar_1.rgba").exists() {
            return; // assets/local is a gitignored local cache
        }
        let mut app = App::new();
        let mut images = Assets::<Image>::default();
        let def0 = crate::assets::bro_defs::BROS[0];
        let hud = HudSprites::load(&root, &mut images, &def0);
        let normal_avatar = hud.avatar.clone();
        let dead_avatar = hud.dead_avatar.clone();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(images);
        app.insert_resource(hud);
        app.insert_resource(ActiveBroDef(def0));
        app.insert_resource(BroUnlocks::default());
        app.insert_resource(PlayerLives(2));
        app.insert_resource(PendingBroSwitch::default());
        app.insert_resource(CutsceneQueue::default());
        app.insert_resource(SeenIntros::default());
        app.insert_resource(MissionFail::default());
        let spawn = Vec2::new(48.0, 8.0);
        let player = app
            .world_mut()
            .spawn((
                Sprite::default(),
                Transform::from_xyz(300.0, 150.0, 0.0),
                Visibility::Inherited,
                Player {
                    spawn,
                    vel: Vec2::new(10.0, -20.0),
                    facing: -1.0,
                    grounded: true,
                    ducking: false,
                    on_ladder: false,
                    wall_dir: 1,
                    action: Action::Run,
                    frame: 3,
                    frame_counter: 0.0,
                    frame_rate: 0.0667,
                    coyote: 0.0,
                    jump_buffer: 0.0,
                    jump_hold: 0.0,
                    fire_counter: 0.0,
                    was_fire: false,
                    gun_frame: 0,
                    gun_counter: 0.0,
                    knife_hand: 0,
                    last_knife_stab_y: 0.0,
                    special_ammo: 6,
                    using_special: false,
                    special_thrown: false,
                },
                PlayerLife {
                    dead: true,
                    timer: 1.8,
                    invuln: 0.0,
                    hit_applied: false,
                },
            ))
            .id();
        let gun = app
            .world_mut()
            .spawn((Sprite::default(), GunVisual, Visibility::Inherited))
            .id();
        let lives_sprite = app
            .world_mut()
            .spawn((Sprite::default(), HudLivesText))
            .id();
        let avatar_sprite = app.world_mut().spawn((Sprite::default(), HudAvatar)).id();
        app.add_systems(
            Update,
            (
                |mut time: ResMut<Time>| {
                    time.advance_by(Duration::from_secs_f64(1.0 / 60.0));
                },
                crate::player::update_player_life,
            )
                .chain(),
        );
        // On death the life is spent at once, HUD shows LIVES 1 + the skull
        // avatar, the body uses the grounded death frame and the gun hides.
        app.update();
        assert_eq!(app.world().resource::<PlayerLives>().0, 1);
        assert_eq!(
            app.world().get::<Sprite>(lives_sprite).unwrap().image,
            app.world().resource::<HudSprites>().lives[1]
        );
        assert_eq!(
            app.world().get::<Sprite>(avatar_sprite).unwrap().image,
            dead_avatar
        );
        let body_sprite = app.world().get::<Sprite>(player).unwrap();
        assert_eq!(body_sprite.rect, Some(Rect::new(160.0, 0.0, 192.0, 32.0)));
        assert_eq!(
            *app.world().entity(gun).get::<Visibility>().unwrap(),
            Visibility::Hidden
        );
        assert_eq!(
            *app.world().entity(player).get::<Visibility>().unwrap(),
            Visibility::Inherited
        );
        assert!(app.world().entity(player).get::<PlayerLife>().unwrap().dead);
        // After the 1.8 s respawn delay the hero returns at the checkpoint.
        for _ in 0..115 {
            app.update();
        }
        let life = app.world().entity(player).get::<PlayerLife>();
        let life = life.unwrap();
        assert!(!life.dead);
        assert!(life.invuln > 0.0);
        let tf = app.world().entity(player).get::<Transform>().unwrap();
        assert!((tf.translation.x - spawn.x).abs() < 0.01);
        assert!((tf.translation.y - (spawn.y + SPRITE_OFFSET_Y)).abs() < 0.01);
        assert_eq!(
            *app.world().entity(player).get::<Visibility>().unwrap(),
            Visibility::Inherited
        );
        assert_eq!(
            *app.world().entity(gun).get::<Visibility>().unwrap(),
            Visibility::Inherited
        );
        assert_eq!(app.world().resource::<PlayerLives>().0, 1);
        assert_eq!(
            app.world().get::<Sprite>(avatar_sprite).unwrap().image,
            normal_avatar
        );
        let next = app.world().resource::<PendingBroSwitch>().0;
        // Before freeing any cage, only Rambro (id 0) is unlocked, so death
        // respawns as Rambro with no intro cutscene (`Player.RespawnBro(false)`).
        assert_eq!(
            next.map(|d| d.id),
            Some(crate::assets::bro_defs::BROS[0].id)
        );
        assert_eq!(app.world().resource::<CutsceneQueue>().0, None);
    }

    #[test]
    fn bro_unlocks_match_original_rescue_progression_and_death_pool() {
        let mut unlocks = BroUnlocks::default();
        // Start: only Rambro (0) is unlocked; dying respawns Rambro, no intro.
        let (b0, intro0) = unlocks.select_next_bro(0, false);
        assert_eq!((b0.id, intro0), (0, false));

        // 1st rescue (`freed_bros = 1`): unlocks Brommando (1) + plays intro.
        unlocks.free_bro();
        let (b1, intro1) = unlocks.select_next_bro(0, true);
        assert_eq!(b1.id, 1);
        assert!(intro1);

        // Dying as Brommando respawns strictly from unlocked pool {0, 1} -> Rambro (0),
        // never an unopened bro like B.A. Broracus (2), and plays no intro.
        let (respawn, intro_r) = unlocks.select_next_bro(1, false);
        assert_eq!(respawn.id, 0);
        assert!(!intro_r);

        // 2nd rescue (`freed_bros = 2`, below threshold 3): no new bro unlocked,
        // swaps within unlocked pool {0, 1} without intro.
        unlocks.free_bro();
        let (b2, intro2) = unlocks.select_next_bro(0, true);
        assert_eq!(b2.id, 1);
        assert!(!intro2);

        // 3rd rescue (`freed_bros = 3`): unlocks B.A. Broracus (2) + plays intro.
        unlocks.free_bro();
        let (b3, intro3) = unlocks.select_next_bro(1, true);
        assert_eq!(b3.id, 2);
        assert!(intro3);
    }

    #[test]
    fn last_life_death_starts_mission_fail_instead_of_respawn() {
        use crate::assets::HudSprites;
        use crate::cutscene::{CutsceneQueue, SeenIntros};
        use crate::flow::MissionFail;
        use crate::hud::HudAvatar;
        use crate::player::{Action, ActiveBroDef, GunVisual, PlayerLife};
        let root = local_assets_dir();
        if !root.join("bros/1_body.rgba").exists() || !root.join("props/avatar_1.rgba").exists() {
            return;
        }
        let mut app = App::new();
        let mut images = Assets::<Image>::default();
        let def0 = crate::assets::bro_defs::BROS[0];
        let hud = HudSprites::load(&root, &mut images, &def0);
        app.insert_resource(Time::<()>::default());
        app.insert_resource(images);
        app.insert_resource(hud);
        app.insert_resource(ActiveBroDef(def0));
        app.insert_resource(PlayerLives(1));
        app.insert_resource(PendingBroSwitch::default());
        app.insert_resource(CutsceneQueue::default());
        app.insert_resource(SeenIntros::default());
        app.insert_resource(MissionFail::default());
        let spawn = Vec2::new(48.0, 8.0);
        let player = app
            .world_mut()
            .spawn((
                Sprite::default(),
                Transform::from_xyz(300.0, 150.0, 0.0),
                Visibility::Inherited,
                Player {
                    spawn,
                    vel: Vec2::ZERO,
                    facing: 1.0,
                    grounded: false,
                    ducking: false,
                    on_ladder: false,
                    wall_dir: 0,
                    action: Action::Idle,
                    frame: 0,
                    frame_counter: 0.0,
                    frame_rate: 0.0667,
                    coyote: 0.0,
                    jump_buffer: 0.0,
                    jump_hold: 0.0,
                    fire_counter: 0.0,
                    was_fire: false,
                    gun_frame: 0,
                    gun_counter: 0.0,
                    knife_hand: 0,
                    last_knife_stab_y: 0.0,
                    special_ammo: 6,
                    using_special: false,
                    special_thrown: false,
                },
                PlayerLife {
                    dead: true,
                    timer: 1.8,
                    invuln: 0.0,
                    hit_applied: false,
                },
            ))
            .id();
        app.world_mut()
            .spawn((Sprite::default(), GunVisual, Visibility::Inherited));
        app.world_mut().spawn((Sprite::default(), HudLivesText));
        app.world_mut().spawn((Sprite::default(), HudAvatar));
        app.add_systems(
            Update,
            (
                |mut time: ResMut<Time>| {
                    time.advance_by(Duration::from_secs_f64(1.0 / 60.0));
                },
                crate::player::update_player_life,
            )
                .chain(),
        );
        app.update();
        assert_eq!(app.world().resource::<PlayerLives>().0, 0);
        // Airborne death uses falling death frame col 4.
        assert_eq!(
            app.world().get::<Sprite>(player).unwrap().rect,
            Some(Rect::new(128.0, 0.0, 160.0, 32.0))
        );
        assert!(!app.world().resource::<MissionFail>().active);
        for _ in 0..115 {
            app.update();
        }
        assert!(app.world().resource::<MissionFail>().active);
        assert!(app.world().entity(player).get::<PlayerLife>().unwrap().dead);
        assert!(app.world().resource::<PendingBroSwitch>().0.is_none());
        assert!(app.world().resource::<CutsceneQueue>().0.is_none());
    }

    #[test]
    fn explosive_projectile_emits_prefab_explosion_on_death() {
        let Some(level) = real_level() else {
            return;
        };
        let mut app = spawn_world(level);
        let rocket = crate::assets::bro_defs::BROS[1].projectile;
        app.world_mut().spawn((
            Bullet {
                vel: Vec2::ZERO,
                life: 0.001,
                anim_time: 0.0,
                def: rocket,
                pierce_left: 1,
                hit_cooldown: 0.0,
            },
            Transform::from_xyz(200.0, 200.0, 0.0),
            Sprite::default(),
        ));
        app.add_systems(
            Update,
            (
                |mut time: ResMut<Time>| {
                    time.advance_by(Duration::from_secs_f64(1.0 / 60.0));
                },
                crate::player::update_bullets,
            )
                .chain(),
        );
        app.update();
        let booms: Vec<_> = app
            .world_mut()
            .resource_mut::<Messages<crate::player::Explosion>>()
            .drain()
            .collect();
        assert_eq!(booms.len(), 1);
        assert_eq!(booms[0].radius, 32.0);
        assert_eq!(booms[0].damage, 10);
        assert!(
            app.world_mut()
                .query::<&Bullet>()
                .iter(app.world())
                .next()
                .is_none()
        );
    }

    #[test]
    fn seeking_bullet_steers_toward_nearest_enemy() {
        let Some(level) = real_level() else {
            return;
        };
        let mut app = spawn_world(level);
        let target = Vec2::new(200.0, 200.0);
        app.world_mut().spawn((
            Mook {
                vel: Vec2::ZERO,
                facing: 1.0,
                grounded: true,
                frame: 0,
                frame_counter: 0.0,
                gun_frame: 0,
                fire_timer: 0.0,
                fire_anim: 0.0,
                alive: true,
                gun: Entity::PLACEHOLDER,
                stun: 0.0,
            },
            Transform::from_xyz(target.x, target.y, 0.0),
        ));
        let seeking = crate::assets::bro_defs::BROS[7].projectile;
        assert_eq!(seeking.class, "BulletSeeking");
        let start = target + Vec2::new(40.0, 24.0);
        let bullet_e = app
            .world_mut()
            .spawn((
                Bullet {
                    vel: Vec2::new(0.0, 400.0),
                    life: seeking.life,
                    anim_time: 0.0,
                    def: seeking,
                    pierce_left: 1,
                    hit_cooldown: 0.0,
                },
                Transform::from_xyz(start.x, start.y, 0.0),
                Sprite::default(),
            ))
            .id();
        app.add_systems(
            Update,
            (
                |mut time: ResMut<Time>| {
                    time.advance_by(Duration::from_secs_f64(1.0 / 60.0));
                },
                crate::player::update_bullets,
            )
                .chain(),
        );
        app.update();
        let bullet = app.world().get::<Bullet>(bullet_e).expect("bullet alive");
        assert!(
            bullet.vel.x < 0.0,
            "steers left toward target: {:?}",
            bullet.vel
        );
        assert!(
            bullet.vel.y < 400.0,
            "steers down toward target: {:?}",
            bullet.vel
        );
    }

    #[test]
    fn slime_drop_falls_with_prefab_gravity() {
        let Some(level) = real_level() else {
            return;
        };
        let mut app = spawn_world(level);
        let slime = crate::assets::bro_defs::BROS[38].projectile;
        assert_eq!(slime.gravity, 1800.0);
        let bullet_e = app
            .world_mut()
            .spawn((
                Bullet {
                    vel: Vec2::ZERO,
                    life: slime.life,
                    anim_time: 0.0,
                    def: slime,
                    pierce_left: 1,
                    hit_cooldown: 0.0,
                },
                Transform::from_xyz(200.0, 200.0, 0.0),
                Sprite::default(),
            ))
            .id();
        app.add_systems(
            Update,
            (
                |mut time: ResMut<Time>| {
                    time.advance_by(Duration::from_secs_f64(1.0 / 60.0));
                },
                crate::player::update_bullets,
            )
                .chain(),
        );
        app.update();
        let bullet = app.world().get::<Bullet>(bullet_e).expect("slime alive");
        assert!(bullet.vel.y < -20.0, "gravity pulls down: {:?}", bullet.vel);
    }

    #[test]
    fn bouncing_bomb_reverses_off_the_floor() {
        let Some(level) = real_level() else {
            return;
        };
        let grid = TerrainGrid::from_level(&level);
        let col = 30i32;
        let mut floor_row = None;
        for row in 0..level.height as i32 {
            if grid.is_solid(col, row)
                && !grid.is_solid(col, row + 1)
                && !grid.is_solid(col, row + 2)
            {
                floor_row = Some(row);
                break;
            }
        }
        let floor_top = floor_row.expect("open floor tile") as f32 * TILE + 8.0;
        let mut app = spawn_world(level);
        let bomb = crate::assets::bro_defs::BROS[36].projectile;
        assert_eq!(bomb.class, "DemolitionBroBomb");
        let half_y = 2.5 * (bomb.size / 8.0);
        let bullet_e = app
            .world_mut()
            .spawn((
                Bullet {
                    vel: Vec2::new(0.0, -100.0),
                    life: bomb.life,
                    anim_time: 0.0,
                    def: bomb,
                    pierce_left: 1,
                    hit_cooldown: 0.0,
                },
                Transform::from_xyz(col as f32 * TILE, floor_top + half_y + 1.0, 0.0),
                Sprite::default(),
            ))
            .id();
        app.add_systems(
            Update,
            (
                |mut time: ResMut<Time>| {
                    time.advance_by(Duration::from_secs_f64(1.0 / 60.0));
                },
                crate::player::update_bullets,
            )
                .chain(),
        );
        app.update();
        let bullet = app
            .world()
            .get::<Bullet>(bullet_e)
            .expect("bomb survives bounce");
        assert!(bullet.vel.y > 0.0, "bounces up: {:?}", bullet.vel);
    }

    #[test]
    fn piercing_projectile_hits_multiple_mooks() {
        let Some(level) = real_level() else {
            return;
        };
        let mut app = spawn_world(level);
        let pos = Vec2::new(200.0, 200.0);
        let mut mooks = vec![];
        for _ in 0..3 {
            let gun = app.world_mut().spawn(()).id();
            let e = app
                .world_mut()
                .spawn((
                    Mook {
                        vel: Vec2::ZERO,
                        facing: 1.0,
                        grounded: true,
                        frame: 0,
                        frame_counter: 0.0,
                        gun_frame: 0,
                        fire_timer: 0.0,
                        fire_anim: 0.0,
                        alive: true,
                        gun,
                        stun: 0.0,
                    },
                    Transform::from_xyz(pos.x, pos.y + 2.0, 0.0),
                ))
                .id();
            mooks.push(e);
        }
        let def = crate::assets::bro_defs::BROS[12].projectile;
        assert_eq!(def.class, "BulletSnakeBroskin");
        assert_eq!(def.max_penetrations, 8);
        let bullet_e = app
            .world_mut()
            .spawn((
                Bullet {
                    vel: Vec2::ZERO,
                    life: def.life,
                    anim_time: 0.0,
                    def,
                    pierce_left: def.max_penetrations as i32,
                    hit_cooldown: 0.0,
                },
                Transform::from_xyz(pos.x, pos.y, 0.0),
            ))
            .id();
        app.add_systems(Update, resolve_doodad_hits);
        app.update();
        for e in mooks {
            assert!(app.world().get_entity(e).is_err(), "mook killed by pierce");
        }
        let bullet = app
            .world()
            .get::<Bullet>(bullet_e)
            .expect("bullet survives");
        assert_eq!(bullet.pierce_left, 5);
        assert!(bullet.hit_cooldown > 0.0);
    }

    #[test]
    fn xebro_sword_hitbox_hits_multiple_mooks() {
        let Some(level) = real_level() else {
            return;
        };
        let mut app = spawn_world(level);
        let pos = Vec2::new(200.0, 200.0);
        let mut mooks = vec![];
        for _ in 0..2 {
            let gun = app.world_mut().spawn(()).id();
            let e = app
                .world_mut()
                .spawn((
                    Mook {
                        vel: Vec2::ZERO,
                        facing: 1.0,
                        grounded: true,
                        frame: 0,
                        frame_counter: 0.0,
                        gun_frame: 0,
                        fire_timer: 0.0,
                        fire_anim: 0.0,
                        alive: true,
                        gun,
                        stun: 0.0,
                    },
                    Transform::from_xyz(pos.x, pos.y + 2.0, 0.0),
                ))
                .id();
            mooks.push(e);
        }
        let def = crate::assets::bro_defs::BROS[35].projectile;
        app.world_mut().spawn((
            Bullet {
                vel: Vec2::ZERO,
                life: def.life,
                anim_time: 0.0,
                def,
                pierce_left: def.max_penetrations as i32,
                hit_cooldown: 0.0,
            },
            Transform::from_xyz(pos.x, pos.y, 0.0),
            Sprite::default(),
        ));
        app.add_systems(Update, resolve_doodad_hits);
        app.update();
        for e in mooks {
            assert!(app.world().get_entity(e).is_err(), "sword kills mook");
        }
    }

    #[test]
    fn flashbang_stun_pulse_blinds_nearby_mooks() {
        let Some(level) = real_level() else {
            return;
        };
        let mut app = spawn_world(level);
        let pos = Vec2::new(200.0, 200.0);
        let gun = app.world_mut().spawn(()).id();
        let mook_e = app
            .world_mut()
            .spawn((
                Mook {
                    vel: Vec2::ZERO,
                    facing: 1.0,
                    grounded: true,
                    frame: 0,
                    frame_counter: 0.0,
                    gun_frame: 0,
                    fire_timer: 0.0,
                    fire_anim: 0.0,
                    alive: true,
                    gun,
                    stun: 0.0,
                },
                Transform::from_xyz(pos.x, pos.y + 2.0, 0.0),
            ))
            .id();
        app.world_mut()
            .resource_mut::<Messages<crate::player::FlashStun>>()
            .write(crate::player::FlashStun { pos, radius: 48.0 });
        app.add_systems(Update, apply_flash_stun);
        app.update();
        assert_eq!(app.world().get::<Mook>(mook_e).unwrap().stun, 3.0);
    }

    #[test]
    fn freeze_pulse_freezes_mooks_blue() {
        let Some(level) = real_level() else {
            return;
        };
        let mut app = spawn_world(level);
        app.add_message::<crate::player::FreezePulse>();
        let pos = Vec2::new(200.0, 200.0);
        let gun = app.world_mut().spawn(()).id();
        let mook_e = app
            .world_mut()
            .spawn((
                Mook {
                    vel: Vec2::ZERO,
                    facing: 1.0,
                    grounded: true,
                    frame: 0,
                    frame_counter: 0.0,
                    gun_frame: 0,
                    fire_timer: 0.0,
                    fire_anim: 0.0,
                    alive: true,
                    gun,
                    stun: 0.0,
                },
                Sprite::default(),
                Transform::from_xyz(pos.x, pos.y, 0.0),
            ))
            .id();
        app.world_mut()
            .resource_mut::<Messages<crate::player::FreezePulse>>()
            .write(crate::player::FreezePulse { pos, radius: 64.0 });
        app.add_systems(Update, apply_freeze_pulse);
        app.update();
        assert_eq!(app.world().get::<Mook>(mook_e).unwrap().stun, 4.5);
        assert_ne!(
            app.world().get::<Sprite>(mook_e).unwrap().color,
            Color::WHITE,
            "frozen Mook is tinted icy blue"
        );
    }

    #[test]
    fn mook_panic_burning_corpse_and_satan_boss_fight_behaviors() {
        let Some(level) = real_level() else {
            return;
        };
        let mut app = spawn_world(level);
        app.add_message::<VfxEvent>();
        app.add_message::<Sfx>();
        advance_app(&mut app);
        app.add_systems(
            Update,
            (
                apply_explosions,
                update_mooks,
                update_mook_corpses,
                update_pure_evil,
            )
                .chain(),
        );

        // 1. Blast near an existing Mook panics/ignites it (outside lethal radius)
        // and a direct blast kills another Mook and launches a flying MookCorpse!
        let mook_pos = app
            .world_mut()
            .query::<(&Mook, &Transform)>()
            .iter(app.world())
            .next()
            .expect("Level1a has Mooks")
            .1
            .translation
            .truncate();
        app.world_mut()
            .resource_mut::<Messages<crate::player::Explosion>>()
            .write(crate::player::Explosion {
                pos: mook_pos + Vec2::new(56.0, 0.0),
                radius: 44.0,
                damage: 25,
            });
        app.update();
        let panicked = app
            .world_mut()
            .query::<&MookExtra>()
            .iter(app.world())
            .any(|ex| ex.panic > 0.0 && ex.burning > 0.0);
        assert!(panicked, "nearby blast panics and ignites Mook");

        // Direct blast on a Mook spawns a physics MookCorpse.
        app.world_mut()
            .resource_mut::<Messages<crate::player::Explosion>>()
            .write(crate::player::Explosion {
                pos: mook_pos,
                radius: 48.0,
                damage: 25,
            });
        app.update();
        assert!(
            app.world_mut()
                .query::<&MookCorpse>()
                .iter(app.world())
                .count()
                >= 1,
            "fatal blast launches a physics MookCorpse"
        );

        // 2. Authentic `Satan` + `SatanAI` behavior (`Satan.cs` + `SatanAI.cs`):
        // place hero near Satan on the roof -> Satan stops and laughs maniacally
        // (cols 17..20) WITHOUT firing any `EnemyBullet`, panics/flees on hit,
        // and plays his 22-frame dramatic death disintegration (`cols 25..45`)!
        let (evil_e, evil_pos) = app
            .world_mut()
            .query::<(Entity, &PureEvil, &Transform)>()
            .iter(app.world())
            .next()
            .map(|(e, _, tf)| (e, tf.translation.truncate()))
            .expect("Level1a has Satan");
        app.world_mut().spawn((
            Player {
                spawn: evil_pos - Vec2::new(90.0, 0.0),
                vel: Vec2::ZERO,
                facing: 1.0,
                grounded: true,
                ducking: false,
                on_ladder: false,
                wall_dir: 0,
                action: Action::Idle,
                frame: 0,
                frame_counter: 0.0,
                frame_rate: 0.0667,
                coyote: 0.0,
                jump_buffer: 0.0,
                jump_hold: 0.0,
                fire_counter: 0.0,
                was_fire: false,
                gun_frame: 0,
                gun_counter: 0.0,
                knife_hand: 0,
                last_knife_stab_y: 0.0,
                special_ammo: 3,
                using_special: false,
                special_thrown: false,
            },
            Transform::from_xyz(evil_pos.x - 90.0, evil_pos.y, 0.0),
        ));
        for _ in 0..8 {
            app.update();
        }
        assert!(
            app.world().get::<SatanAi>(evil_e).unwrap().using_special,
            "SatanAI intercepts Fire into maniacal laugh (special1)"
        );
        assert_eq!(
            app.world_mut()
                .query::<&EnemyBullet>()
                .iter(app.world())
                .count(),
            0,
            "Satan is unarmed (`UseFire() {{}}`) and fires zero bullets"
        );
        // Trigger `AnimateDeath` and advance through all 22 soul-disintegration frames.
        app.world_mut().get_mut::<PureEvil>(evil_e).unwrap().alive = false;
        for _ in 0..110 {
            app.update();
        }
        assert!(
            app.world().get_entity(evil_e).is_err(),
            "Satan despawns cleanly after his 22-frame AnimateDeath sequence"
        );
    }

    #[test]
    fn grounded_mook_corpse_falls_when_floor_under_it_breaks() {
        let mut grid = TerrainGrid {
            width: 8,
            height: 8,
            cells: vec![vec![0; 8]; 8],
            back: vec![vec![0; 8]; 8],
            ..default()
        };
        grid.cells[0].fill(1);
        grid.cells[3][4] = 1; // upper floor at y=48 (top=56)

        let mut app = App::new();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(grid);
        app.add_message::<VfxEvent>();
        app.add_systems(
            Update,
            (
                |mut time: ResMut<Time>| {
                    time.advance_by(Duration::from_secs_f64(1.0 / 60.0));
                },
                update_mook_corpses,
            )
                .chain(),
        );
        let ce = app
            .world_mut()
            .spawn((
                MookCorpse {
                    kind: MookKind::Regular,
                    headless: false,
                    vel: Vec2::ZERO,
                    life: 5.0,
                    grounded: true,
                    blow: Vec2::ZERO,
                    hp: 0,
                    time: 0.0,
                },
                Sprite::default(),
                Transform::from_xyz(4.0 * TILE, 56.0 + SPRITE_OFFSET_Y, Z_ENEMY),
            ))
            .id();

        // Floor intact -> stays grounded at y=56 + SPRITE_OFFSET_Y.
        app.update();
        assert!(app.world().get::<MookCorpse>(ce).unwrap().grounded);
        let y0 = app.world().get::<Transform>(ce).unwrap().translation.y;

        // Destroy the floor block underneath the grounded corpse.
        app.world_mut().resource_mut::<TerrainGrid>().cells[3][4] = 0;
        for _ in 0..35 {
            app.update();
        }
        let y1 = app.world().get::<Transform>(ce).unwrap().translation.y;
        assert!(
            y1 < y0 - 30.0,
            "corpse must fall when its floor breaks ({y0} -> {y1})"
        );
        assert!(
            app.world().get::<MookCorpse>(ce).unwrap().grounded,
            "corpse lands cleanly on the lower floor"
        );
    }

    #[test]
    fn explosion_carves_real_level_terrain() {
        let Some(level) = real_level() else {
            return;
        };
        let mut app = spawn_world(level);
        let center = {
            let grid = app.world().resource::<TerrainGrid>();
            let col = 30i32;
            let mut row = None;
            for y in 0..grid.height as i32 {
                if grid.is_solid(col, y) && !grid.is_solid(col, y + 1) {
                    row = Some(y);
                    break;
                }
            }
            Vec2::new(col as f32 * TILE, row.unwrap() as f32 * TILE)
        };
        app.world_mut()
            .resource_mut::<Messages<crate::player::Explosion>>()
            .write(crate::player::Explosion {
                pos: center,
                radius: 20.0,
                damage: 25,
            });
        let hp = crate::terrain::TerrainHealth::from_grid(app.world().resource::<TerrainGrid>());
        app.insert_resource(hp);
        app.add_systems(Update, apply_explosions);
        app.update();
        let grid = app.world().resource::<TerrainGrid>();
        assert_eq!(grid.raw(30, (center.y / TILE) as i32), 0, "dirt carved");
        assert!(app.world().resource::<crate::terrain::TerrainDirty>().0);
    }

    #[test]
    fn freed_hobro_rescue_animation_grants_life_and_queues_swap() {
        let Some(level) = real_level() else {
            return;
        };
        let root = local_assets_dir();
        let mut images = Assets::<Image>::default();
        let terrain = L1TerrainSprites::load(&root, &mut images);
        let doodads = DoodadSprites::load(&root, &mut images);
        let render = doodads.clone();
        let grid = TerrainGrid::from_level(&level);
        let spawn_grid = grid.clone();
        let hud = HudSprites::load(&root, &mut images, &crate::assets::bro_defs::BROS[0]);
        let mut app = App::new();
        app.add_message::<crate::player::Explosion>();
        app.add_message::<crate::player::FlashStun>();
        app.insert_resource(crate::terrain::TerrainDirty::default());
        app.insert_resource(images);
        app.insert_resource(Time::<()>::default());
        app.insert_resource(grid);
        app.insert_resource(doodads);
        app.insert_resource(hud);
        app.insert_resource(ActiveBroDef(crate::assets::bro_defs::BROS[0]));
        app.insert_resource(BroUnlocks::default());
        app.insert_resource(PlayerLives(1));
        app.insert_resource(PendingBroSwitch::default());
        app.insert_resource(CutsceneQueue::default());
        app.insert_resource(SeenIntros::default());
        app.add_systems(Startup, move |mut commands: Commands| {
            spawn_doodads(&mut commands, &render, &terrain, &spawn_grid, &level);
        });
        app.update();
        let (hobro_tf, hobro_e) = {
            let mut q = app.world_mut().query::<(Entity, &Transform, &Rescue)>();
            let (e, tf, _) = q.iter(app.world()).next().expect("rescue hobro");
            (tf.translation.truncate(), e)
        };
        app.world_mut().get_mut::<Rescue>(hobro_e).unwrap().freed = true;
        let (player, tf) = test_player(hobro_tf - Vec2::new(0.0, SPRITE_OFFSET_Y));
        app.world_mut().spawn((player, tf, Sprite::default()));
        let life_sprite = app
            .world_mut()
            .spawn((Sprite::default(), HudLivesText))
            .id();
        app.add_systems(
            Update,
            (
                |mut time: ResMut<Time>| {
                    time.advance_by(Duration::from_secs_f64(1.0 / 60.0));
                },
                update_rescue,
            )
                .chain(),
        );
        for _ in 0..120 {
            app.update();
        }
        let r = app.world().get::<Rescue>(hobro_e).unwrap();
        assert!(r.done, "rescue animation completed");
        assert_eq!(app.world().resource::<PlayerLives>().0, 2);
        assert_ne!(
            app.world().get::<Sprite>(life_sprite).unwrap().image,
            Handle::default()
        );
        let pending = app.world().resource::<PendingBroSwitch>();
        assert_eq!(pending.0.map(|d| d.id), Some(1));
        assert!(!pending.1, "cage rescue swaps bro in place");
        assert_eq!(app.world().resource::<CutsceneQueue>().0, Some(1));
    }

    #[test]
    fn mook_respects_wall_line_of_sight_and_faces_patrol_direction() {
        let mut grid = TerrainGrid {
            width: 14,
            height: 6,
            cells: vec![vec![0; 14]; 6],
            back: vec![vec![0; 14]; 6],
            ..default()
        };
        grid.cells[0].fill(1);
        // Solid wall at column 6 between hero (col 3) and mook (col 9).
        for row in &mut grid.cells[1..=4] {
            row[6] = 1;
        }
        let mut app = App::new();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(grid);
        app.insert_resource(DoodadSprites::default());
        let (player, ptf) = test_player(Vec2::new(3.0 * TILE, 8.0));
        app.world_mut().spawn((player, ptf, Sprite::default()));
        let gun = app
            .world_mut()
            .spawn((Sprite::default(), Visibility::Hidden, MookGun))
            .id();
        let mook_e = app
            .world_mut()
            .spawn((
                Sprite::default(),
                Transform::from_xyz(9.0 * TILE, 8.0 + SPRITE_OFFSET_Y, Z_ENEMY),
                Mook {
                    vel: Vec2::ZERO,
                    facing: -1.0,
                    grounded: true,
                    frame: 0,
                    frame_counter: 0.0,
                    gun_frame: 0,
                    fire_timer: 0.0,
                    fire_anim: 0.0,
                    alive: true,
                    gun,
                    stun: 0.0,
                },
            ))
            .id();
        app.add_systems(
            Update,
            (
                |mut time: ResMut<Time>| {
                    time.advance_by(Duration::from_secs_f64(1.0 / 60.0));
                },
                update_mooks,
            )
                .chain(),
        );
        for _ in 0..20 {
            app.update();
        }
        assert_eq!(
            count::<EnemyBullet>(&mut app),
            0,
            "mook must not shoot through a solid wall"
        );
        let m = app.world().get::<Mook>(mook_e).unwrap();
        assert_eq!(
            m.facing,
            m.vel.x.signum(),
            "patrolling mook faces its movement direction"
        );
        assert!(
            m.fire_timer >= 0.35,
            "reaction timer stays armed until target is sighted"
        );

        // Remove the wall: mook spots the hero and fires after the reaction delay.
        for row in 1..=4 {
            app.world_mut().resource_mut::<TerrainGrid>().cells[row][6] = 0;
        }
        app.update();
        assert_eq!(
            count::<EnemyBullet>(&mut app),
            0,
            "mook does not fire instantaneously on frame 0 of sight"
        );
        for _ in 0..30 {
            app.update();
        }
        assert!(
            count::<EnemyBullet>(&mut app) >= 1,
            "mook fires once sight is clear and reaction delay elapses"
        );
    }

    /// `TriggerManager.CreateScriptedBlock` and `Cage.Update`.
    #[test]
    fn a_cage_comes_down_whole_under_its_parachute() {
        let Some(level) = real_level() else {
            return;
        };
        let app = |shot: bool| {
            let mut app = spawn_world(level.clone());
            let old: Vec<Entity> = {
                let mut cages = app.world_mut().query_filtered::<Entity, With<Cage>>();
                cages.iter(app.world()).collect()
            };
            for cage in old {
                app.world_mut().despawn(cage);
            }
            let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
            for row in &mut grid.cells {
                row[1..5].fill(0);
            }
            grid.cells[2][1..5].fill(2);
            advance_app(&mut app);
            let world = app.world_mut();
            let mut images = world.resource_mut::<Assets<Image>>();
            let art = L1TerrainSprites::load(&local_assets_dir(), &mut images);
            let sprites = world.resource::<DoodadSprites>().clone();
            let corner = Vec2::new(2.0, 12.0) * TILE;
            spawn_parachuted_cage(&mut world.commands(), &sprites, &art, corner);
            world.flush();
            app.add_plugins(TransformPlugin);
            app.add_systems(Update, (strike_canopies, update_falling_cages).chain());
            app.update();
            if shot {
                app.world_mut()
                    .resource_mut::<Messages<crate::player::Explosion>>()
                    .write(crate::player::Explosion {
                        pos: Vec2::new(40.0, 220.0),
                        radius: 16.0,
                        damage: 5,
                    });
            }
            app
        };
        let cage = |app: &mut App| {
            let mut cages = app.world_mut().query::<(&Cage, &Transform)>();
            let (cage, at) = cages.single(app.world()).unwrap();
            (cage.broken, at.translation.truncate())
        };
        let frames = |app: &mut App, count: u32| (0..count).for_each(|_| app.update());

        let mut whole = app(false);
        assert_eq!(cage(&mut whole).1.x, 40.0);
        frames(&mut whole, 60);
        let (broken, at) = cage(&mut whole);
        assert!(!broken && at.y > 75.0 && at.y < 80.0, "{at}");
        frames(&mut whole, 60);
        assert_eq!(cage(&mut whole), (false, Vec2::new(40.0, 56.0)));
        assert_eq!(count::<CageCanopy>(&mut whole), 0);

        let mut torn = app(true);
        frames(&mut torn, 60);
        assert!(cage(&mut torn).0, "it has fallen to pieces");
    }

    #[test]
    fn explosion_breaks_nearby_cage_and_frees_hobro() {
        let Some(level) = real_level() else {
            return;
        };
        let mut app = spawn_world(level);
        let cage_pos = {
            let mut q = app.world_mut().query::<(&Cage, &Transform)>();
            q.iter(app.world())
                .find(|(c, _)| !c.broken)
                .map(|(_, tf)| tf.translation.truncate())
                .unwrap()
        };
        app.world_mut()
            .resource_mut::<Messages<crate::player::Explosion>>()
            .write(crate::player::Explosion {
                pos: cage_pos + Vec2::new(20.0, 0.0),
                radius: 32.0,
                damage: 25,
            });
        app.add_systems(Update, apply_explosions);
        app.update();
        let broken = app
            .world_mut()
            .query::<&Cage>()
            .iter(app.world())
            .filter(|c| c.broken)
            .count();
        let freed = app
            .world_mut()
            .query::<&Rescue>()
            .iter(app.world())
            .filter(|r| r.freed)
            .count();
        assert_eq!(broken, 1, "explosion breaks cage");
        assert_eq!(freed, 1, "breaking cage frees its hobro");
    }

    #[test]
    fn cutscene_freezes_enemy_bullets() {
        let grid = TerrainGrid {
            width: 10,
            height: 6,
            cells: vec![vec![0; 10]; 6],
            back: vec![vec![0; 10]; 6],
            ..default()
        };
        let mut app = App::new();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(grid);
        app.insert_resource(CutsceneState {
            active: true,
            timer: 0.0,
            ..default()
        });
        let (player, ptf) = test_player(Vec2::new(64.0, 32.0));
        let pe = app
            .world_mut()
            .spawn((player, ptf, Sprite::default(), PlayerLife::default()))
            .id();
        let be = app
            .world_mut()
            .spawn((
                EnemyBullet {
                    vel: Vec2::new(-170.0, 0.0),
                    life: 1.0,
                },
                Transform::from_xyz(68.0, 40.0, 0.0),
                Sprite::default(),
            ))
            .id();
        app.add_systems(
            Update,
            (
                |mut time: ResMut<Time>| {
                    time.advance_by(Duration::from_secs_f64(1.0 / 60.0));
                },
                update_enemy_bullets,
            )
                .chain(),
        );
        app.update();
        assert!(
            !app.world().get::<PlayerLife>(pe).unwrap().dead,
            "frozen hero cannot be killed during a cutscene"
        );
        let btf = app.world().get::<Transform>(be).unwrap();
        assert!((btf.translation.x - 68.0).abs() < 0.01);
    }

    /// Real bullet/fuse/rocket systems around one block at cell `(4, 1)`, with
    /// one Rambro bullet flying right at height `bullet_y`.
    fn shot_block_app(raw: u8, bullet_y: f32) -> App {
        let mut grid = TerrainGrid {
            width: 8,
            height: 40,
            cells: vec![vec![0; 8]; 40],
            back: vec![vec![0; 8]; 40],
            ..default()
        };
        grid.cells[1][4] = raw;
        let mut app = App::new();
        app.add_message::<crate::player::Explosion>();
        app.add_message::<crate::player::FlashStun>();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(crate::terrain::TerrainHealth::from_grid(&grid));
        app.insert_resource(grid);
        app.insert_resource(crate::terrain::TerrainDirty::default());
        app.world_mut().spawn((
            Bullet {
                vel: Vec2::new(400.0, 0.0),
                life: 0.45,
                anim_time: 0.0,
                def: crate::assets::bro_defs::BROS[0].projectile,
                pierce_left: 1,
                hit_cooldown: 0.0,
            },
            Sprite::default(),
            Transform::from_xyz(40.0, bullet_y, 0.0),
        ));
        app.add_systems(
            Update,
            (
                |mut time: ResMut<Time>| {
                    time.advance_by(Duration::from_secs_f64(1.0 / 60.0));
                },
                crate::player::update_bullets,
                update_lit_barrels,
                crate::player::update_barrel_explosions,
                update_propane_rockets,
            )
                .chain(),
        );
        app
    }

    #[test]
    fn a_bullet_lights_the_barrel() {
        let mut app = shot_block_app(16, 16.0);
        for _ in 0..4 {
            app.update();
        }
        assert_eq!(app.world().resource::<TerrainGrid>().raw(4, 1), 16);
        assert_eq!(app.world().resource::<TerrainGrid>().lit_barrels.len(), 1);
        let mut booms = 0;
        for _ in 0..12 {
            app.update();
            let mut all = app
                .world_mut()
                .resource_mut::<Messages<crate::player::Explosion>>();
            booms += all.drain().count();
        }
        assert_eq!(app.world().resource::<TerrainGrid>().raw(4, 1), 0);
        assert_eq!(booms, 1);
    }

    /// Runs up to `frames` frames and reports whether anything exploded.
    fn explodes_within(app: &mut App, frames: usize) -> bool {
        (0..frames).any(|_| {
            app.update();
            !app.world()
                .resource::<Messages<crate::player::Explosion>>()
                .is_empty()
        })
    }

    #[test]
    fn shot_propane_tank_burns_launches_and_explodes() {
        // The tank is two cells tall: hits on both halves must light it.
        for bullet_y in [16.0, 32.0] {
            let mut app = shot_block_app(17, bullet_y);
            // Checked right after the first contact, before any ricochet.
            assert!(!explodes_within(&mut app, 5));
            let grid = app.world().resource::<TerrainGrid>();
            assert!(grid.lit_barrels.contains_key(&(4, 1)), "y={bullet_y}");
            assert!(!explodes_within(&mut app, 25));
            assert_eq!(
                app.world().resource::<TerrainGrid>().raw(4, 1),
                17,
                "a lit tank stays in place while it burns (y={bullet_y})"
            );
            assert_eq!(count::<PropaneRocket>(&mut app), 0);

            assert!(!explodes_within(&mut app, 40));
            assert_eq!(app.world().resource::<TerrainGrid>().raw(4, 1), 0);
            assert!(app.world().resource::<crate::terrain::TerrainDirty>().0);
            assert_eq!(
                count::<PropaneRocket>(&mut app),
                1,
                "the tank must launch after its 1 s fuse (y={bullet_y})"
            );
            assert!(explodes_within(&mut app, 90), "y={bullet_y}");
        }
    }

    #[test]
    fn a_barrel_rolled_as_propane_becomes_a_two_cell_tank() {
        let Some(mut level) = real_level() else {
            return;
        };
        for row in &mut level.raw_terrain {
            row[0] = 0;
        }
        // Column 0 makes the propane roll 0, below any chance.
        level.meta.propane_prob = 0.4;
        level.raw_terrain[1][0] = 16;
        let mut grid = TerrainGrid::from_level(&level);
        assert_eq!(grid.raw(0, 1), 17);
        assert!(grid.is_solid(0, 2));
        // A hit on the empty cell above the base lights the tank.
        let mut hp = crate::terrain::TerrainHealth::from_grid(&grid);
        let hit = crate::terrain::damage_terrain_cell(&mut grid, &mut hp, 0, 2, 1);
        assert_eq!(hit, crate::terrain::CellDamageResult::IgnitedBarrel);
        assert!(grid.lit_barrels.contains_key(&(0, 1)));
        // The fuse goes with the cell.
        grid.collapse_cell(0, 1);
        assert!(grid.lit_barrels.is_empty());
    }

    /// A tank at `(3, 5)` on a ledge that ends after column `ledge_end`, above
    /// a floor in row 0, with the hero pushing it right.
    fn pushed_tank_app(ledge_end: usize) -> App {
        let mut grid = TerrainGrid {
            width: 10,
            height: 40,
            cells: vec![vec![0; 10]; 40],
            back: vec![vec![0; 10]; 40],
            ..default()
        };
        grid.cells[0].fill(1);
        grid.cells[4][1..=ledge_end].fill(1);
        grid.cells[5][3] = 17;
        let mut app = App::new();
        app.add_message::<crate::player::Explosion>();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(crate::terrain::TerrainHealth::from_grid(&grid));
        app.insert_resource(grid);
        app.insert_resource(crate::terrain::TerrainDirty::default());
        app.insert_resource(crate::terrain::BarrelPushState::default());
        app.insert_resource(crate::input::PlayerInput {
            move_x: 1.0,
            ..Default::default()
        });
        let (mut player, ptf) = test_player(Vec2::new(35.0, 72.0));
        player.grounded = true;
        app.world_mut()
            .spawn((player, ptf, Sprite::default(), PlayerLife::default()));
        app.add_systems(
            Update,
            (
                |mut time: ResMut<Time>| {
                    time.advance_by(Duration::from_secs_f64(1.0 / 60.0));
                },
                update_rolling_barrels,
                update_lit_barrels,
            )
                .chain(),
        );
        app
    }

    /// Frames until `done`, with nothing blowing up or burning on the way.
    fn frames_until(app: &mut App, what: &str, done: impl Fn(&mut App) -> bool) -> usize {
        for frame in 0..240 {
            if done(app) {
                return frame;
            }
            assert!(!explodes_within(app, 1), "exploded before {what}");
            assert_eq!(count::<FirePatch>(app), 0);
        }
        panic!("never: {what}");
    }

    #[test]
    fn a_tank_falling_off_a_ledge_burns_where_it_lands_and_launches() {
        let mut app = pushed_tank_app(3);
        frames_until(&mut app, "landing", |app| {
            let mut barrels = app.world_mut().query::<&crate::terrain::RollingBarrel>();
            barrels
                .iter(app.world())
                .any(|b| b.phase == crate::terrain::BarrelPhase::Landed)
        });
        frames_until(&mut app, "launch", |app| count::<PropaneRocket>(app) == 1);
        assert_eq!(count::<crate::terrain::RollingBarrel>(&mut app), 0);
    }

    #[test]
    fn a_tank_rolled_onto_firm_ground_lights_up_and_cannot_be_pushed_again() {
        let mut app = pushed_tank_app(8);
        let settled = |app: &mut App| app.world().resource::<TerrainGrid>().raw(4, 5) == 17;
        frames_until(&mut app, "settling", settled);
        let grid = app.world().resource::<TerrainGrid>();
        assert!(grid.lit_barrels.contains_key(&(4, 5)));
        // Up against the burning tank.
        let mut players = app.world_mut().query::<(&Player, &mut Transform)>();
        for (_, mut tf) in players.iter_mut(app.world_mut()) {
            tf.translation.x = 51.0;
        }
        let burning = frames_until(&mut app, "launch", |app| count::<PropaneRocket>(app) == 1);
        assert!((55..=62).contains(&burning), "{burning} frames");
        assert_eq!(count::<crate::terrain::RollingBarrel>(&mut app), 0);
    }

    #[test]
    fn shot_exploding_flesh_never_vanishes_silently() {
        let mut app = shot_block_app(37, 16.0);
        assert!(explodes_within(&mut app, 80));
        assert_eq!(app.world().resource::<TerrainGrid>().raw(4, 1), 0);
        assert!(app.world().resource::<crate::terrain::TerrainDirty>().0);
    }

    #[test]
    fn final_checkpoint_calls_extraction_helicopter_and_emits_sfx() {
        let Some(level) = real_level() else {
            return;
        };
        let mut app = spawn_world(level);
        app.add_message::<crate::audio::Sfx>();
        app.insert_resource(ExtractionState::default());

        let evil_pos = {
            let mut q = app.world_mut().query::<(&PureEvil, &Transform)>();
            q.single(app.world()).unwrap().1.translation.truncate()
        };
        let mook_positions: Vec<Vec2> = {
            let mut q = app.world_mut().query::<(&Mook, &Transform)>();
            q.iter(app.world())
                .map(|(_, tf)| feet_of(tf, SPRITE_OFFSET_Y) + Vec2::new(0.0, 7.0))
                .collect()
        };
        let final_cp = Vec2::new(49.0 * TILE, 27.0 * TILE);
        let (player, ptf) = test_player(Vec2::new(final_cp.x, final_cp.y - 8.0));
        app.world_mut().spawn((player, ptf, Sprite::default()));
        // Clear Satan and guarding mooks so the final checkpoint unlocks.
        let mut pdef = crate::assets::bro_defs::BROS[0].projectile;
        pdef.damage = 10;
        for target in std::iter::once(evil_pos).chain(mook_positions) {
            app.world_mut().spawn((
                Bullet {
                    vel: Vec2::ZERO,
                    life: 1.0,
                    anim_time: 0.0,
                    def: pdef,
                    pierce_left: 1,
                    hit_cooldown: 0.0,
                },
                Transform::from_xyz(target.x, target.y, 0.0),
            ));
        }
        advance_app(&mut app);
        app.add_systems(Update, (resolve_doodad_hits, update_checkpoints).chain());
        app.update();
        app.update();

        assert_eq!(
            app.world().resource::<ExtractionState>().phase,
            crate::extraction::ExtractionPhase::Approaching,
            "activating the final checkpoint summons the extraction helicopter"
        );
        let sfx: Vec<_> = app
            .world_mut()
            .resource_mut::<Messages<crate::audio::Sfx>>()
            .drain()
            .collect();
        assert!(sfx.contains(&crate::audio::Sfx::SatanDeath));
        assert!(sfx.contains(&crate::audio::Sfx::GibSplat));
        assert!(sfx.contains(&crate::audio::Sfx::Checkpoint));
    }

    #[test]
    fn falling_crate_crushes_mook_into_gibs_and_shatters_on_floor() {
        let mut grid = TerrainGrid {
            width: 8,
            height: 8,
            cells: vec![vec![0; 8]; 8],
            back: vec![vec![0; 8]; 8],
            ..default()
        };
        grid.cells[0].fill(1);
        let mut app = App::new();
        app.add_message::<Sfx>();
        app.add_message::<VfxEvent>();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(grid);
        app.add_systems(Update, update_falling_blocks);

        // Mook standing on floor at col=3 (x=48, y=14), FallingBlock overhead at y=44.
        let gun = app.world_mut().spawn_empty().id();
        app.world_mut().spawn((
            Mook {
                vel: Vec2::ZERO,
                facing: 1.0,
                grounded: true,
                frame: 0,
                frame_counter: 0.0,
                gun_frame: 0,
                fire_timer: 1.0,
                fire_anim: 0.0,
                alive: true,
                gun,
                stun: 0.0,
            },
            Transform::from_xyz(48.0, 14.0, 0.0),
        ));
        app.world_mut().spawn((
            crate::terrain::FallingBlock {
                vel_y: -40.0,
                raw: 18,
                variant: 0,
                home: (3, 3),
            },
            Transform::from_xyz(48.0, 44.0, 0.0),
        ));

        let mut got_gib = false;
        for _ in 0..25 {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(Duration::from_secs_f32(1.0 / 60.0));
            app.update();
            for ev in app.world_mut().resource_mut::<Messages<VfxEvent>>().drain() {
                if matches!(ev, VfxEvent::Gibs { crushed: true, .. }) {
                    got_gib = true;
                }
            }
        }
        assert!(got_gib, "falling crate tears Mook apart");
        assert_eq!(count::<Mook>(&mut app), 0, "crushed Mook despawned");
        assert_eq!(
            count::<crate::terrain::FallingBlock>(&mut app),
            0,
            "falling block shattered on floor impact"
        );
    }

    #[test]
    fn fire_patch_ignites_mook_burns_wood_and_spreads_to_neighbors() {
        let mut grid = TerrainGrid {
            width: 8,
            height: 6,
            cells: vec![vec![0; 8]; 6],
            back: vec![vec![0; 8]; 6],
            ..default()
        };
        grid.cells[1][1..7].fill(4); // flammable wooden bridge planks
        let hp = crate::terrain::TerrainHealth::from_grid(&grid);
        let mut app = App::new();
        app.add_message::<Sfx>();
        app.add_message::<VfxEvent>();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(grid);
        app.insert_resource(hp);
        app.insert_resource(crate::terrain::TerrainDirty::default());
        app.add_systems(Update, update_fire_patches);

        let gun = app.world_mut().spawn_empty().id();
        let me = app
            .world_mut()
            .spawn((
                Mook {
                    vel: Vec2::ZERO,
                    facing: 1.0,
                    grounded: true,
                    frame: 0,
                    frame_counter: 0.0,
                    gun_frame: 0,
                    fire_timer: 1.0,
                    fire_anim: 0.0,
                    alive: true,
                    gun,
                    stun: 0.0,
                },
                MookExtra::default(),
                Transform::from_xyz(48.0, 26.0, 0.0),
            ))
            .id();
        app.world_mut()
            .spawn((FirePatch::new(3.0, 2), Transform::from_xyz(48.0, 26.0, 0.0)));

        for _ in 0..90 {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(Duration::from_secs_f32(1.0 / 60.0));
            app.update();
        }
        let ex = app.world().get::<MookExtra>(me).unwrap();
        assert!(
            ex.burning > 0.0 && ex.panic > 0.0,
            "FirePatch ignites Mook into burning panic ({ex:?})"
        );
        assert!(
            count::<FirePatch>(&mut app) >= 2,
            "FirePatch spreads to adjacent flammable bridge planks"
        );
        assert!(
            app.world().resource::<crate::terrain::TerrainDirty>().0,
            "FirePatch burns through wooden bridge plank underneath"
        );
    }

    #[test]
    fn cage_falls_crushes_mook_and_shatters_freeing_hobro_when_floor_breaks() {
        use std::time::Duration;
        let mut grid = TerrainGrid {
            width: 10,
            height: 10,
            cells: vec![vec![0; 10]; 10],
            back: vec![vec![0; 10]; 10],
            ..default()
        };
        grid.cells[0].fill(1); // lower floor at y = 0 (top = 8)
        grid.cells[4][4] = 1; // upper ledge under cage left col
        grid.cells[4][5] = 1; // upper ledge under cage right col

        let mut app = App::new();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(grid);
        app.insert_resource(crate::vfx::CameraShake::default());
        app.add_message::<Sfx>();
        app.add_message::<VfxEvent>();
        app.add_systems(Update, update_falling_cages);

        // Spawn cage resting on row 4 (top = 72 -> cage center y = 88, x = 4*16 + 8 = 72).
        let hobro = app
            .world_mut()
            .spawn((
                Sprite::default(),
                Transform::from_xyz(72.0, 89.0, Z_DOODAD - 0.1),
                Rescue {
                    freed: false,
                    vel_y: 0.0,
                    state: 0,
                    frame: 0,
                    frame_counter: 0.0,
                    timer: 0.0,
                    done: false,
                },
            ))
            .id();
        let bubble = app
            .world_mut()
            .spawn((
                Sprite::default(),
                Transform::from_xyz(72.0, 108.0, Z_DOODAD + 0.5),
                SaveMeBubble {
                    timer: 0.0,
                    anim: 0.0,
                },
            ))
            .id();
        let cage = app
            .world_mut()
            .spawn((
                Sprite::default(),
                Transform::from_xyz(72.0, 88.0, Z_DOODAD),
                Visibility::Inherited,
                Cage {
                    broken: false,
                    bubble: Some(bubble),
                    hobro: Some(hobro),
                    rested: false,
                    falling: false,
                    vel_y: 0.0,
                },
            ))
            .id();
        // Mook patrolling on lower floor directly beneath the cage.
        let gun = app.world_mut().spawn_empty().id();
        let mook = app
            .world_mut()
            .spawn((
                Sprite::default(),
                Transform::from_xyz(72.0, 23.0, Z_DOODAD),
                Mook {
                    vel: Vec2::ZERO,
                    facing: 1.0,
                    grounded: true,
                    frame: 0,
                    frame_counter: 0.0,
                    gun_frame: 0,
                    fire_timer: 1.0,
                    fire_anim: 0.0,
                    alive: true,
                    gun,
                    stun: 0.0,
                },
            ))
            .id();

        // While supported, cage stays put.
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f64(1.0 / 60.0));
        app.update();
        assert!(!app.world().entity(cage).get::<Cage>().unwrap().falling);

        // Destroy both floor tiles beneath the cage -> cage falls, crushes Mook,
        // lands on lower floor (top = 8 -> center = 24), shatters, and frees Hobro!
        {
            let mut g = app.world_mut().resource_mut::<TerrainGrid>();
            g.cells[4][4] = 0;
            g.cells[4][5] = 0;
        }
        for _ in 0..45 {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(Duration::from_secs_f64(1.0 / 60.0));
            app.update();
        }
        assert!(
            app.world().get_entity(mook).is_err(),
            "falling cage crushed the Mook underneath"
        );
        let c = app.world().entity(cage).get::<Cage>().unwrap();
        assert!(c.broken, "cage shattered open on ground impact");
        assert!(!c.falling, "cage settled on lower floor");
        assert_eq!(
            *app.world().entity(cage).get::<Visibility>().unwrap(),
            Visibility::Hidden
        );
        let h = app.world().entity(hobro).get::<Rescue>().unwrap();
        assert!(h.freed, "Hobro was freed when the falling cage shattered");
        let h_y = app
            .world()
            .entity(hobro)
            .get::<Transform>()
            .unwrap()
            .translation
            .y;
        assert!(
            h_y < 40.0,
            "Hobro fell down to the lower floor with the cage (y={h_y})"
        );
    }

    /// `ZMook.prefab`: `Parachute` at 1.7 px, and the picture is 32 px high.
    #[test]
    fn a_canopy_hangs_at_the_shoulders_of_an_enemy() {
        let mut app = App::new();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(TerrainGrid {
            width: 12,
            height: 14,
            cells: vec![vec![0; 12]; 14],
            back: vec![vec![0; 12]; 14],
            ..default()
        });
        app.add_systems(Update, update_mooks);
        let sprites = DoodadSprites::default();
        app.insert_resource(sprites.clone());
        let feet = Vec2::new(64.0, 112.0);
        let world = app.world_mut();
        let commands = &mut world.commands();
        let mook = spawn_mook_entity(commands, &sprites, feet, MookKind::Regular, true, false);
        world.flush();
        for _ in 0..5 {
            let world = app.world_mut();
            let mut canopies = world.query_filtered::<&Transform, With<MookParachute>>();
            let canopy = canopies.single(world).unwrap().translation;
            let body = world.get::<Transform>(mook).unwrap().translation;
            let over = canopy.y - (body.y - SPRITE_OFFSET_Y);
            assert!((over - 17.7).abs() < 0.01, "{over}");
            let mut time = world.resource_mut::<Time>();
            time.advance_by(Duration::from_secs_f64(1.0 / 60.0));
            app.update();
        }
    }

    #[test]
    fn parachuting_mook_lands_safely_and_never_leaves_orphaned_parachutes() {
        let mut grid = TerrainGrid {
            width: 12,
            height: 14,
            cells: vec![vec![0; 12]; 14],
            back: vec![vec![0; 12]; 14],
            ..default()
        };
        grid.cells[0].fill(1);
        let mut app = App::new();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(grid);
        app.insert_resource(crate::terrain::TerrainDirty::default());
        app.insert_resource(DoodadSprites::default());
        app.add_message::<crate::player::Explosion>();
        app.add_systems(Update, (update_mooks, apply_explosions).chain());

        // 1) Spawn a parachuting Mook 100 px above the floor (> 56 px fall-death height):
        // it must drift gently down, survive landing, and immediately despawn its parachute!
        let mook_a = {
            let w = app.world_mut();
            let sprites = w.resource::<DoodadSprites>().clone();
            let mut cmds = w.commands();
            let e = spawn_mook_entity(
                &mut cmds,
                &sprites,
                Vec2::new(4.0 * TILE, 112.0),
                MookKind::Regular,
                true,
                false,
            );
            w.flush();
            e
        };
        assert_eq!(count::<MookParachute>(&mut app), 1);

        // Descend ~2.5 s at -48 px/s until landing on y = 8.
        for _ in 0..160 {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(Duration::from_secs_f64(1.0 / 60.0));
            app.update();
        }
        assert!(
            app.world()
                .get::<Mook>(mook_a)
                .is_some_and(|m| m.alive && m.grounded),
            "parachuting Mook survives >56 px descent and lands alive"
        );
        assert_eq!(
            count::<MookParachute>(&mut app),
            0,
            "parachute despawns cleanly once the Mook touches ground"
        );

        // 2) Spawn a 2nd parachuting Mook and blow it up midair -> parachute must ALSO vanish!
        let _mook_b = {
            let w = app.world_mut();
            let sprites = w.resource::<DoodadSprites>().clone();
            let mut cmds = w.commands();
            let e = spawn_mook_entity(
                &mut cmds,
                &sprites,
                Vec2::new(7.0 * TILE, 112.0),
                MookKind::Regular,
                true,
                false,
            );
            w.flush();
            e
        };
        assert_eq!(count::<MookParachute>(&mut app), 1);
        app.world_mut()
            .resource_mut::<Messages<crate::player::Explosion>>()
            .write(crate::player::Explosion {
                pos: Vec2::new(7.0 * TILE, 112.0 + SPRITE_OFFSET_Y),
                radius: 48.0,
                damage: 25,
            });
        for _ in 0..3 {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(Duration::from_secs_f64(1.0 / 60.0));
            app.update();
        }
        assert_eq!(
            count::<MookParachute>(&mut app),
            0,
            "midair explosion never leaves an orphaned parachute hanging in the sky"
        );
    }

    #[test]
    fn suicide_mook_detonation_kills_player_and_damages_tank() {
        let mut grid = TerrainGrid {
            width: 12,
            height: 6,
            cells: vec![vec![0; 12]; 6],
            back: vec![vec![0; 12]; 6],
            ..default()
        };
        grid.cells[0].fill(1);

        let setup_app = |grid: TerrainGrid, invuln: f32, with_tank: bool| {
            let mut app = App::new();
            app.add_message::<crate::player::Explosion>();
            app.add_message::<crate::player::EnemyExplosion>();
            app.add_message::<Sfx>();
            app.add_message::<VfxEvent>();
            app.insert_resource(Time::<()>::default());
            app.insert_resource(grid);
            app.insert_resource(DoodadSprites::default());
            app.insert_resource(crate::player::ActiveSpecialBuffs::default());

            let (player, ptf) = test_player(Vec2::new(3.0 * TILE, 8.0));
            let pe = app
                .world_mut()
                .spawn((
                    player,
                    ptf,
                    Sprite::default(),
                    PlayerLife {
                        dead: false,
                        timer: 0.0,
                        invuln,
                        hit_applied: false,
                    },
                ))
                .id();

            let tank_e = if with_tank {
                let te = app
                    .world_mut()
                    .spawn((
                        crate::player::bros::tank_bro_tank::TankBroTank::default(),
                        Transform::from_xyz(
                            3.0 * TILE,
                            8.0 + crate::player::bros::tank_bro_tank::TANK_OFFSET_Y,
                            0.0,
                        ),
                    ))
                    .id();
                app.world_mut()
                    .resource_mut::<crate::player::ActiveSpecialBuffs>()
                    .tank_bro
                    .piloting = Some(te);
                Some(te)
            } else {
                None
            };

            // Spawn charging MookKind::Suicide within 16 px of the hero.
            {
                let w = app.world_mut();
                let sprites = w.resource::<DoodadSprites>().clone();
                let mut cmds = w.commands();
                spawn_mook_entity(
                    &mut cmds,
                    &sprites,
                    Vec2::new(3.0 * TILE + 14.0, 8.0),
                    MookKind::Suicide,
                    false,
                    false,
                );
                w.flush();
            }

            app.add_systems(Update, (update_mooks, update_enemy_bullets).chain());
            (app, pe, tank_e)
        };

        // 1) Vulnerable hero is killed and knocked back by charging MookSuicide.
        let (mut app, pe, _) = setup_app(grid.clone(), 0.0, false);
        for _ in 0..5 {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(Duration::from_secs_f64(1.0 / 60.0));
            app.update();
        }
        assert!(
            app.world().get::<PlayerLife>(pe).unwrap().dead,
            "charging MookSuicide detonation must kill vulnerable hero (MookSuicide.cs:225)"
        );
        assert!(
            app.world().get::<Player>(pe).unwrap().vel.y > 100.0,
            "suicide blast must kick hero away"
        );
        assert!(
            count::<FirePatch>(&mut app) >= 1,
            "suicide blast must ignite the ground (setGroundAlight: true)"
        );

        // 2) Invulnerable hero survives the suicide blast!
        let (mut app, pe, _) = setup_app(grid.clone(), 1.0, false);
        for _ in 0..5 {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(Duration::from_secs_f64(1.0 / 60.0));
            app.update();
        }
        assert!(
            !app.world().get::<PlayerLife>(pe).unwrap().dead,
            "invulnerable hero (life.invuln > 0) must survive MookSuicide blast"
        );

        // 3) Piloted TankBroTank absorbs damage (9 HP) while keeping the hero alive!
        let (mut app, pe, tank_e) = setup_app(grid, 0.0, true);
        let te = tank_e.unwrap();
        let initial_hp = app
            .world()
            .get::<crate::player::bros::tank_bro_tank::TankBroTank>(te)
            .unwrap()
            .hp;
        for _ in 0..5 {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(Duration::from_secs_f64(1.0 / 60.0));
            app.update();
        }
        let after_hp = app
            .world()
            .get::<crate::player::bros::tank_bro_tank::TankBroTank>(te)
            .unwrap()
            .hp;
        assert_eq!(
            after_hp,
            initial_hp - 9,
            "MookSuicide blast must deal 9 damage to TankBroTank"
        );
        assert!(
            !app.world().get::<PlayerLife>(pe).unwrap().dead,
            "hero piloting tank must not die directly from MookSuicide blast"
        );
    }

    #[test]
    fn barrel_rolls_when_pushed_falls_down_ladder_and_explodes_on_landing() {
        // Layout (10x8 grid):
        // - Row 0: solid floor everywhere (cols 0..10).
        // - Row 4: elevated platform on cols 1..=4, ladder shaft at col 5 (rows 1..=4).
        // - Standing oil barrel (raw=16, variant=1) at (3, 5).
        // - Mook standing on row 0 floor at col 5 (underneath the ladder shaft!).
        let mut grid = TerrainGrid {
            width: 10,
            height: 8,
            cells: vec![vec![0; 10]; 8],
            back: vec![vec![0; 10]; 8],
            ..default()
        };
        grid.cells[0].fill(1);
        grid.cells[4][1..=4].fill(1);
        for row in &mut grid.cells[1..=4] {
            row[5] = 6; // ladder shaft at col 5
        }
        grid.cells[5][3] = 16; // barrel at (3, 5)
        // oil barrel variant
        let (variant, turns) = (1, 0);
        grid.rolled
            .insert((3, 5), crate::terrain::Rolled { variant, turns });

        let mut app = App::new();
        let hp = crate::terrain::TerrainHealth::from_grid(&grid);
        app.add_message::<crate::player::Explosion>();
        app.add_message::<Sfx>();
        app.add_message::<VfxEvent>();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(grid);
        app.insert_resource(hp);
        app.insert_resource(crate::terrain::TerrainDirty::default());
        app.insert_resource(crate::terrain::BarrelPushState::default());
        app.insert_resource(crate::vfx::CameraShake::default());
        app.insert_resource(crate::input::PlayerInput {
            move_x: 1.0,
            ..Default::default()
        });

        // Hero standing on row 4 platform (feet.y = 4*16 + 8 = 72) pushing right against (3, 5)
        // Left face of col 3 is x = 48 - 8 = 40; hero stops at x = 40 - 5 = 35.
        let (mut player, ptf) = test_player(Vec2::new(35.0, 72.0));
        player.grounded = true;
        let pe = app
            .world_mut()
            .spawn((player, ptf, Sprite::default(), PlayerLife::default()))
            .id();

        // Mook standing on row 0 floor at col 5 (x = 80, feet.y = 8).
        let gun = app.world_mut().spawn_empty().id();
        let me = app
            .world_mut()
            .spawn((
                Mook {
                    vel: Vec2::ZERO,
                    facing: -1.0,
                    grounded: true,
                    frame: 0,
                    frame_counter: 0.0,
                    gun_frame: 0,
                    fire_timer: 1.0,
                    fire_anim: 0.0,
                    alive: true,
                    stun: 0.0,
                    gun,
                },
                Sprite::default(),
                Transform::from_xyz(5.0 * TILE, 8.0 + SPRITE_OFFSET_Y, Z_ENEMY),
            ))
            .id();

        app.add_systems(
            Update,
            (
                update_rolling_barrels,
                crate::player::update_barrel_explosions,
            )
                .chain(),
        );

        // 1) Push barrel from (3, 5) right onto supported cell (4, 5).
        let mut saw_rolling = false;
        for _ in 0..35 {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(Duration::from_secs_f64(1.0 / 60.0));
            app.update();
            if count::<crate::terrain::RollingBarrel>(&mut app) > 0 {
                saw_rolling = true;
            }
            if app.world().resource::<TerrainGrid>().raw(4, 5) == 16 {
                break;
            }
        }
        assert!(saw_rolling, "pushing barrel must spawn RollingBarrel");
        {
            let g = app.world().resource::<TerrainGrid>();
            assert_eq!(g.raw(3, 5), 0, "original barrel cell cleared");
            assert_eq!(g.raw(4, 5), 16, "barrel settled into (4, 5)");
            assert_eq!(
                crate::terrain::barrel_variant_at(g, 4, 5),
                1,
                "rolled barrel must preserve its variant"
            );
        }
        assert_eq!(
            count::<crate::terrain::RollingBarrel>(&mut app),
            0,
            "settled barrel despawns its RollingBarrel entity"
        );

        // 2) Move hero up to push the barrel from (4, 5) onto ladder shaft col 5!
        app.world_mut()
            .get_mut::<Transform>(pe)
            .unwrap()
            .translation
            .x = 51.0;
        let mut saw_falling = false;
        let mut saw_explosion = false;
        for _ in 0..90 {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(Duration::from_secs_f64(1.0 / 60.0));
            app.update();
            {
                let mut q = app.world_mut().query::<&crate::terrain::RollingBarrel>();
                for b in q.iter(app.world()) {
                    if b.phase == crate::terrain::BarrelPhase::Falling {
                        saw_falling = true;
                    }
                }
            }
            let booms: Vec<_> = app
                .world_mut()
                .resource_mut::<Messages<crate::player::Explosion>>()
                .drain()
                .collect();
            if !booms.is_empty() {
                saw_explosion = true;
                break;
            }
        }
        assert!(
            saw_falling,
            "barrel rolled onto ladder shaft (raw=6) must transition to BarrelPhase::Falling"
        );
        assert!(
            saw_explosion,
            "falling barrel must explode upon hitting solid floor at row 0"
        );
        assert_eq!(
            count::<crate::terrain::RollingBarrel>(&mut app),
            0,
            "exploded barrel must despawn"
        );
        assert_eq!(
            app.world().resource::<TerrainGrid>().raw(5, 5),
            0,
            "barrel must NOT settle on top of the ladder"
        );
        assert!(
            app.world().get_entity(me).is_err(),
            "falling barrel must crush the Mook standing at the bottom of the ladder"
        );
        assert!(
            count::<FirePatch>(&mut app) >= 1,
            "oil barrel (variant=1) must spawn a FirePatch on impact detonation"
        );
    }

    #[test]
    fn suicide_mook_charges_off_cliff_and_ladder_without_stalling() {
        // Ledge at row 4 cols 0..=4, ladder shaft at col 5 (raw=6), solid floor at row 0.
        let mut grid = TerrainGrid {
            width: 12,
            height: 8,
            cells: vec![vec![0; 12]; 8],
            back: vec![vec![0; 12]; 8],
            ..default()
        };
        grid.cells[0].fill(1);
        grid.cells[4][..=4].fill(1);
        for row in &mut grid.cells[1..=4] {
            row[5] = 6; // ladder shaft
        }
        let mut app = App::new();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(grid);
        app.insert_resource(DoodadSprites::default());
        app.add_message::<crate::player::Explosion>();
        app.add_message::<crate::player::EnemyExplosion>();
        app.add_message::<crate::audio::Sfx>();
        app.add_message::<crate::vfx::VfxEvent>();
        // Hero standing across the ladder shaft on the right.
        let (player, ptf) = test_player(Vec2::new(136.0, 72.0));
        app.world_mut().spawn((player, ptf, Sprite::default()));
        // Suicide Mook standing right next to the ledge/ladder edge at col 4 (x = 64, y = 72).
        let gun = app
            .world_mut()
            .spawn((Sprite::default(), Transform::default(), Visibility::Hidden))
            .id();
        let me = app
            .world_mut()
            .spawn((
                Mook {
                    vel: Vec2::ZERO,
                    facing: 1.0,
                    grounded: true,
                    alive: true,
                    fire_timer: 0.5,
                    fire_anim: 0.0,
                    frame: 0,
                    frame_counter: 0.0,
                    stun: 0.0,
                    gun,
                    gun_frame: 0,
                },
                MookExtra {
                    kind: MookKind::Suicide,
                    hp: 1,
                    was_grounded: true,
                    ..default()
                },
                Sprite::default(),
                Transform::from_xyz(64.0, 72.0 + SPRITE_OFFSET_Y, 0.0),
            ))
            .id();
        app.add_systems(Update, update_mooks);

        let mut fell_past_ledge = false;
        let mut detonated = false;
        for _ in 0..90 {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(Duration::from_secs_f64(1.0 / 60.0));
            app.update();
            if let Ok(ent) = app.world().get_entity(me)
                && let Some(tf) = ent.get::<Transform>()
                && tf.translation.x > 76.0
                && tf.translation.y - SPRITE_OFFSET_Y < 66.0
            {
                fell_past_ledge = true;
            }
            if !app
                .world_mut()
                .resource_mut::<Messages<crate::player::EnemyExplosion>>()
                .is_empty()
            {
                detonated = true;
                break;
            }
        }
        assert!(
            fell_past_ledge,
            "charging MookSuicide must run straight off the ledge/ladder without stalling"
        );
        assert!(
            detonated,
            "MookSuicide falling down the ladder shaft must detonate on hard impact"
        );
    }

    #[test]
    fn alerted_regular_mook_stops_cleanly_at_cliff_edge_without_creeping() {
        let mut grid = TerrainGrid {
            width: 12,
            height: 6,
            cells: vec![vec![0; 12]; 6],
            back: vec![vec![0; 12]; 6],
            ..default()
        };
        grid.cells[2][..=4].fill(1);
        let mut app = App::new();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(grid);
        app.insert_resource(DoodadSprites::default());
        app.add_message::<crate::player::Explosion>();
        app.add_message::<crate::player::EnemyExplosion>();
        app.add_message::<crate::audio::Sfx>();
        app.add_message::<crate::vfx::VfxEvent>();
        // Hero far to the right across the chasm (`dx > 64`).
        let (player, ptf) = test_player(Vec2::new(150.0, 40.0));
        app.world_mut().spawn((player, ptf, Sprite::default()));
        let gun = app
            .world_mut()
            .spawn((Sprite::default(), Transform::default(), Visibility::Hidden))
            .id();
        let me = app
            .world_mut()
            .spawn((
                Mook {
                    vel: Vec2::ZERO,
                    facing: 1.0,
                    grounded: true,
                    alive: true,
                    fire_timer: 5.0,
                    fire_anim: 0.0,
                    frame: 0,
                    frame_counter: 0.0,
                    stun: 0.0,
                    gun,
                    gun_frame: 0,
                },
                MookExtra {
                    kind: MookKind::Regular,
                    hp: 1,
                    was_grounded: true,
                    ..default()
                },
                Sprite::default(),
                Transform::from_xyz(66.0, 40.0 + SPRITE_OFFSET_Y, 0.0),
            ))
            .id();
        app.add_systems(Update, update_mooks);

        for _ in 0..60 {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(Duration::from_secs_f64(1.0 / 60.0));
            app.update();
        }
        let mook = app.world().get::<Mook>(me).unwrap();
        let tf = app.world().get::<Transform>(me).unwrap();
        assert!(mook.grounded, "alerted regular Mook must stay on the cliff");
        assert!(
            mook.vel.x.abs() < 0.01,
            "alerted regular Mook must halt cleanly at cliff edge (vel.x = {})",
            mook.vel.x
        );
        assert!(
            tf.translation.x <= 72.0,
            "alerted regular Mook must not creep over cliff edge (x = {})",
            tf.translation.x
        );
    }

    /// One enemy that runs over a long floor (top at y = 8).
    fn enemy_on_floor(
        kind: MookKind,
        feet_y: f32,
        hero: Option<Vec2>,
        setup: impl Fn(&mut Mook, &mut MookExtra),
    ) -> (App, Entity) {
        let mut grid = TerrainGrid {
            width: 60,
            height: 12,
            cells: vec![vec![0; 60]; 12],
            back: vec![vec![0; 60]; 12],
            ..default()
        };
        grid.cells[0].fill(1);
        let mut app = App::new();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(grid);
        app.insert_resource(DoodadSprites::default());
        app.add_message::<crate::player::Explosion>();
        app.add_message::<crate::player::EnemyExplosion>();
        app.add_message::<Sfx>();
        app.add_message::<VfxEvent>();
        if let Some(pos) = hero {
            let (player, tf) = test_player(pos);
            app.world_mut().spawn((player, tf, Sprite::default()));
        }
        let gun = app
            .world_mut()
            .spawn((
                Sprite::default(),
                Transform::default(),
                Visibility::Hidden,
                MookGun,
            ))
            .id();
        let mut mook = Mook {
            vel: Vec2::ZERO,
            facing: 1.0,
            grounded: feet_y <= 8.0,
            frame: 0,
            frame_counter: 0.0,
            gun_frame: 0,
            fire_timer: 5.0,
            fire_anim: 0.0,
            alive: true,
            gun,
            stun: 0.0,
        };
        let mut extra = MookExtra {
            kind,
            hp: 1,
            was_grounded: mook.grounded,
            fall_start_y: feet_y,
            ..default()
        };
        setup(&mut mook, &mut extra);
        let enemy = app
            .world_mut()
            .spawn((
                mook,
                extra,
                Sprite::default(),
                Transform::from_xyz(300.0, feet_y + kind.frame_dims().2, 0.0),
            ))
            .id();
        app.add_systems(Update, update_mooks);
        (app, enemy)
    }

    /// Without the pauses of a calm enemy.
    fn walk_on(app: &mut App, enemy: Entity) {
        let mut idle = app.world_mut().get_mut::<Idle>(enemy).unwrap();
        idle.walk_to(900.0);
    }

    /// `DisableWhenOffCamera`.
    #[test]
    fn an_enemy_far_from_the_screen_stands_still() {
        // Where a walker with his feet at `y` is after a second.
        let after_a_second = |kind, y: f32, camera: Vec2| {
            let (mut app, enemy) = enemy_on_floor(kind, y, None, |_, _| {});
            walk_on(&mut app, enemy);
            let view = Transform::from_translation(camera.extend(0.0));
            app.world_mut().spawn((ParallaxCamera, view));
            for _ in 0..60 {
                app.world_mut()
                    .resource_mut::<Time>()
                    .advance_by(Duration::from_secs_f64(1.0 / 60.0));
                app.update();
            }
            let place = app.world().get::<Transform>(enemy).unwrap();
            feet_of(place, kind.frame_dims().2)
        };
        let walker = MookKind::Regular;
        assert_eq!(
            after_a_second(walker, 8.0, Vec2::new(700.0, 100.0)).x,
            300.0
        );
        assert_eq!(
            after_a_second(walker, 8.0, Vec2::new(300.0, 300.0)).x,
            300.0
        );
        assert!(after_a_second(walker, 8.0, Vec2::new(660.0, 100.0)).x > 310.0);
        // He falls to the ground first, but the one with a jetpack hangs in the air.
        let far = Vec2::new(700.0, 100.0);
        assert_eq!(after_a_second(walker, 60.0, far).y, 8.0);
        let flyer = after_a_second(MookKind::Jetpack, 60.0, far);
        assert_eq!(flyer, Vec2::new(300.0, 60.0));
    }

    /// Runs one enemy for a second and returns its dust.
    fn enemy_dust(
        kind: MookKind,
        feet_y: f32,
        hero: Option<Vec2>,
        setup: impl Fn(&mut Mook, &mut MookExtra),
    ) -> Vec<(DustKind, Vec2, Vec2, bool)> {
        let (mut app, enemy) = enemy_on_floor(kind, feet_y, hero, setup);
        walk_on(&mut app, enemy);
        let mut dust = vec![];
        for _ in 0..60 {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(Duration::from_secs_f64(1.0 / 60.0));
            app.update();
            for ev in app.world_mut().resource_mut::<Messages<VfxEvent>>().drain() {
                if let VfxEvent::Dust {
                    kind,
                    pos,
                    vel,
                    bloody,
                    ..
                } = ev
                {
                    dust.push((kind, pos, vel, bloody));
                }
            }
        }
        dust
    }

    #[test]
    fn running_enemies_kick_dust_like_the_bros() {
        for kind in [
            MookKind::Regular,
            MookKind::Suicide,
            MookKind::RiotShield,
            MookKind::BigGuy,
            MookKind::Scout,
            MookKind::Grenadier,
            MookKind::Bazooka,
            MookKind::Skinless,
        ] {
            let dust = enemy_dust(kind, 8.0, None, |_, _| {});
            assert!((8..=11).contains(&dust.len()), "{kind:?}: {}", dust.len());
            for (dust_kind, pos, vel, bloody) in dust {
                assert_eq!(dust_kind, DustKind::Foot);
                assert!((pos.y - 10.0).abs() < 0.01, "{kind:?}: {pos}");
                assert_eq!(vel.x.abs(), 60.5, "{kind:?}");
                assert_eq!(bloody, kind == MookKind::Skinless, "{kind:?}");
            }
        }
    }

    /// The `MookRiotShield` prefab has `useNewFrames` off: four running
    /// frames of 0.045 s in the top row and dust on every second one.
    #[test]
    fn the_shield_mook_runs_with_the_four_old_frames() {
        for (kind, row, columns, frames, frames_per_puff) in [
            (MookKind::RiotShield, 0, 4, 22, 2),
            (MookKind::Regular, 1, 8, 40, 4),
        ] {
            let (mut app, enemy) = enemy_on_floor(kind, 8.0, None, |_, _| {});
            let mut seen = std::collections::BTreeSet::new();
            let mut puff_frames = vec![];
            for _ in 0..60 {
                app.world_mut()
                    .resource_mut::<Time>()
                    .advance_by(Duration::from_secs_f64(1.0 / 60.0));
                app.update();
                let rect = app.world().get::<Sprite>(enemy).unwrap().rect.unwrap();
                let (frame_w, frame_h, _) = kind.frame_dims();
                seen.insert(((rect.min.x / frame_w) as i32, (rect.min.y / frame_h) as i32));
                let puffs = app
                    .world_mut()
                    .resource_mut::<Messages<VfxEvent>>()
                    .drain()
                    .filter(|ev| matches!(ev, VfxEvent::Dust { .. }))
                    .count();
                let frame = app.world().get::<Mook>(enemy).unwrap().frame;
                puff_frames.extend(std::iter::repeat_n(frame, puffs));
            }
            // The first update already runs (`CalculateMovement`).
            let cells: std::collections::BTreeSet<_> = (0..columns).map(|col| (col, row)).collect();
            assert_eq!(seen, cells, "{kind:?}");
            let frame = app.world().get::<Mook>(enemy).unwrap().frame;
            assert!((frame - frames).abs() <= 1, "{kind:?}: {frame}");
            let expected: Vec<i32> = (1..=frame).filter(|f| f % frames_per_puff == 0).collect();
            assert_eq!(puff_frames, expected, "{kind:?}");
        }
    }

    /// `Panic` has no caller for a unit that loses the ground.
    #[test]
    fn enemies_do_not_panic_when_they_lose_the_floor() {
        for kind in [MookKind::Regular, MookKind::BigGuy, MookKind::Grenadier] {
            let (mut app, enemy) = enemy_on_floor(kind, 40.0, None, |mook, extra| {
                mook.grounded = true;
                extra.was_grounded = true;
            });
            let mut sounds = vec![];
            let mut bubbles = 0;
            for _ in 0..30 {
                app.world_mut()
                    .resource_mut::<Time>()
                    .advance_by(Duration::from_secs_f64(1.0 / 60.0));
                app.update();
                let world = app.world_mut();
                sounds.extend(world.resource_mut::<Messages<Sfx>>().drain());
                bubbles += world
                    .resource_mut::<Messages<VfxEvent>>()
                    .drain()
                    .filter(|ev| matches!(ev, VfxEvent::AlertBubble { .. }))
                    .count();
            }
            let extra = app.world().get::<MookExtra>(enemy).unwrap();
            assert!(extra.was_grounded, "{kind:?} landed");
            assert_eq!(extra.panic, 0.0, "{kind:?}");
            assert_eq!((sounds, bubbles), (vec![], 0), "{kind:?}");
        }
    }

    #[test]
    fn a_level_starts_without_panic() {
        let Some(level) = real_level() else {
            return;
        };
        let mut app = spawn_world(level);
        app.add_message::<VfxEvent>();
        app.add_message::<Sfx>();
        app.add_systems(Update, update_mooks);
        // The first frame of a level takes no time.
        for step in [0.0, 1.0 / 60.0, 1.0 / 60.0] {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(Duration::from_secs_f64(step));
            app.update();
            let mut mooks = app.world_mut().query::<&MookExtra>();
            assert!(mooks.iter(app.world()).count() > 0);
            let scared = mooks.iter(app.world()).filter(|ex| ex.panic > 0.0).count();
            assert_eq!(scared, 0);
        }
    }

    /// `AnimateRunning` of `Mook` and its subclasses.
    #[test]
    fn frightened_enemies_run_with_raised_hands() {
        #[derive(Clone, Copy, Debug)]
        enum Fright {
            Panic,
            Burning,
            Charge,
        }
        use Fright::*;
        for (kind, state, row, columns, frames) in [
            (MookKind::Regular, Panic, 0, 21..29, 22),
            (MookKind::Regular, Burning, 0, 21..29, 22),
            (MookKind::RiotShield, Panic, 0, 21..29, 22),
            (MookKind::Grenadier, Panic, 0, 21..29, 22),
            (MookKind::Bazooka, Panic, 0, 21..29, 22),
            (MookKind::Scout, Panic, 0, 21..25, 22),
            (MookKind::BigGuy, Panic, 0, 13..17, 22),
            (MookKind::Skinless, Panic, 0, 21..29, 22),
            (MookKind::Skinless, Burning, 0, 21..25, 25),
            (MookKind::Suicide, Panic, 0, 21..29, 22),
            (MookKind::Suicide, Burning, 0, 21..29, 25),
            (MookKind::Suicide, Charge, 0, 21..29, 30),
            (MookKind::Dog, Panic, 1, 0..8, 25),
            (MookKind::MegaDog, Panic, 1, 0..8, 25),
            (MookKind::AlienXenomorph, Panic, 1, 0..8, 25),
        ] {
            let hero = matches!(state, Charge).then(|| Vec2::new(700.0, 8.0));
            let (mut app, enemy) = enemy_on_floor(kind, 8.0, hero, |_, ex| match state {
                Panic => ex.panic = 9.0,
                Burning => ex.burning = 9.0,
                Charge => {
                    ex.suicide_armed = true;
                    ex.suicide_timer = 9.0;
                }
            });
            let mut seen = std::collections::BTreeSet::new();
            for _ in 0..60 {
                app.world_mut()
                    .resource_mut::<Time>()
                    .advance_by(Duration::from_secs_f64(1.0 / 60.0));
                app.update();
                let rect = app.world().get::<Sprite>(enemy).unwrap().rect.unwrap();
                let (frame_w, frame_h, _) = kind.frame_dims();
                seen.insert(((rect.min.x / frame_w) as i32, (rect.min.y / frame_h) as i32));
            }
            // The first update already runs (`CalculateMovement`).
            let cells: std::collections::BTreeSet<_> = columns.map(|col| (col, row)).collect();
            assert_eq!(seen, cells, "{kind:?} {state:?}");
            let frame = app.world().get::<Mook>(enemy).unwrap().frame;
            assert!((frame - frames).abs() <= 1, "{kind:?} {state:?}: {frame}");
        }
    }

    /// `Mook.AnimateJumping` under a parachute.
    #[test]
    fn a_burning_paratrooper_raises_his_hands() {
        let (mut app, enemy) = enemy_on_floor(MookKind::Regular, 120.0, None, |_, ex| {
            ex.burning = 9.0;
            ex.parachute = Some(Entity::PLACEHOLDER);
        });
        for _ in 0..10 {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(Duration::from_secs_f64(1.0 / 60.0));
            app.update();
        }
        let rect = app.world().get::<Sprite>(enemy).unwrap().rect.unwrap();
        assert_eq!(rect.min.y, 0.0);
        assert!((21.0..29.0).contains(&(rect.min.x / 32.0)), "{rect:?}");
    }

    const ARMED: [MookKind; 6] = [
        MookKind::Regular,
        MookKind::Bazooka,
        MookKind::Jetpack,
        MookKind::BigGuy,
        MookKind::RiotShield,
        MookKind::Skinless,
    ];

    fn step(app: &mut App) {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f64(1.0 / 60.0));
        app.update();
    }

    fn cell_of(rect: Rect) -> (i32, i32) {
        (
            (rect.min.x / rect.width()).round() as i32,
            (rect.min.y / rect.height()).round() as i32,
        )
    }

    /// Cell of the arms with the weapon, `None` while they are hidden.
    fn gun_cell(app: &App, enemy: Entity) -> Option<(i32, i32)> {
        let gun = app.world().get::<Mook>(enemy).unwrap().gun;
        let shown = *app.world().get::<Visibility>(gun).unwrap() != Visibility::Hidden;
        shown.then(|| cell_of(app.world().get::<Sprite>(gun).unwrap().rect.unwrap()))
    }

    fn body_cell(app: &App, enemy: Entity) -> (i32, i32) {
        cell_of(app.world().get::<Sprite>(enemy).unwrap().rect.unwrap())
    }

    /// The renderer of `gunSprite` is enabled in six prefabs only: the other
    /// enemies have their arms in the body sheet.
    #[test]
    fn enemies_never_lose_their_arms() {
        let hero = Some(Vec2::new(420.0, 8.0));
        for (state, feet_y, hero, stun) in [
            ("patrol", 8.0, None, 0.0),
            ("standing", 8.0, None, 9.0),
            ("falling", 60.0, None, 0.0),
            ("hero in sight", 8.0, hero, 0.0),
        ] {
            for kind in ARMED {
                let (mut app, enemy) = enemy_on_floor(kind, feet_y, hero, |mook, ex| {
                    mook.stun = stun;
                    ex.has_shield = true;
                });
                for frame in 0..40 {
                    step(&mut app);
                    let running = body_cell(&app, enemy).1 == 1;
                    // `SkinnedMook.AnimateRunning`: the arms of a charge are in the body.
                    let charge = kind == MookKind::Skinless && hero.is_some() && running;
                    assert_eq!(
                        gun_cell(&app, enemy).is_none(),
                        charge,
                        "{kind:?}, {state}, frame {frame}"
                    );
                }
            }
            for kind in [
                MookKind::Scout,
                MookKind::Grenadier,
                MookKind::Dog,
                MookKind::AlienMelter,
            ] {
                let (mut app, enemy) = enemy_on_floor(kind, feet_y, hero, |mook, _| {
                    mook.stun = stun;
                    mook.fire_timer = 0.0;
                });
                for _ in 0..40 {
                    step(&mut app);
                    assert_eq!(gun_cell(&app, enemy), None, "{kind:?}, {state}");
                }
            }
        }
    }

    #[test]
    fn fear_fire_and_dance_hide_the_weapon() {
        for kind in ARMED {
            for state in ["panic", "burning", "dance", "no shield"] {
                // `AnimateJumping` keeps the arms of a frightened flyer visible.
                let flies = kind == MookKind::Jetpack && state != "dance";
                if flies || state == "no shield" && kind != MookKind::RiotShield {
                    continue;
                }
                let (mut app, enemy) = enemy_on_floor(kind, 8.0, None, |_, ex| {
                    ex.has_shield = state != "no shield";
                    match state {
                        "panic" => ex.panic = 9.0,
                        "burning" => ex.burning = 9.0,
                        "dance" => ex.dance = 9.0,
                        _ => {}
                    }
                });
                // The first update still shows the standing cell.
                step(&mut app);
                for _ in 0..30 {
                    step(&mut app);
                    assert_eq!(gun_cell(&app, enemy), None, "{kind:?}, {state}");
                }
            }
        }
    }

    /// `AnimateDancingFrames`: the arms of a dancer are in the body sheet.
    #[test]
    fn dancing_enemies_play_their_dance() {
        for (kind, first, row) in [
            (MookKind::Regular, 15, 13),
            (MookKind::Jetpack, 15, 13),
            (MookKind::Bazooka, 0, 12),
            (MookKind::BigGuy, 0, 6),
            (MookKind::Scout, 0, 9),
            (MookKind::Grenadier, 20, 11),
            (MookKind::Suicide, 0, 14),
            (MookKind::Dog, 0, 10),
            (MookKind::MegaDog, 0, 7),
            (MookKind::AlienBrute, 0, 7),
        ] {
            let (mut app, enemy) = enemy_on_floor(kind, 8.0, None, |_, ex| ex.dance = 9.0);
            let mut seen = std::collections::BTreeSet::new();
            for _ in 0..60 {
                step(&mut app);
                seen.insert(body_cell(&app, enemy));
            }
            let cells: std::collections::BTreeSet<_> =
                (first..first + 12).map(|col| (col, row)).collect();
            assert_eq!(seen, cells, "{kind:?}");
        }
    }

    /// One moment of a brute: position, speed, facing, and body cell.
    #[derive(Debug, Clone, Copy)]
    struct BruteFrame {
        feet: Vec2,
        vel_x: f32,
        facing: f32,
        cell: (i32, i32),
        hero_dead: bool,
    }

    /// A brute at x = 300 on a floor with the top at y = 8. He faces right.
    fn brute_app(hero: Vec2) -> (App, Entity) {
        let (mut app, brute) =
            enemy_on_floor(MookKind::AlienBrute, 8.0, Some(hero), |_, ex| ex.hp = 100);
        let health =
            crate::terrain::TerrainHealth::from_grid(app.world().resource::<TerrainGrid>());
        app.insert_resource(health);
        app.init_resource::<crate::terrain::TerrainDirty>();
        let world = app.world_mut();
        if let Ok(player) = world.query_filtered::<Entity, With<Player>>().single(world) {
            world.entity_mut(player).insert(PlayerLife::default());
        }
        app.add_systems(Update, update_brute_charges.after(update_mooks));
        (app, brute)
    }

    fn watch_brute(app: &mut App, brute: Entity, seconds: f32) -> Vec<BruteFrame> {
        let frames = (seconds * 60.0).round() as usize;
        (0..frames)
            .map(|_| {
                step(app);
                let world = app.world_mut();
                let hero_dead = world
                    .query::<&PlayerLife>()
                    .iter(world)
                    .any(|life| life.dead);
                let mook = world.get::<Mook>(brute).unwrap();
                BruteFrame {
                    feet: feet_of(world.get::<Transform>(brute).unwrap(), 31.0),
                    vel_x: mook.vel.x,
                    facing: mook.facing,
                    cell: body_cell(app, brute),
                    hero_dead,
                }
            })
            .collect()
    }

    /// Too high for the horns of the brute, but in his sight and in reach.
    const ABOVE_BRUTE: f32 = 34.0;

    /// `AlienBrute.AddSpeedRight`: he stands on the frames 0, 1, 10, and 11,
    /// which last longer.
    #[test]
    fn a_brute_stomps_towards_a_distant_hero() {
        let (mut app, brute) = brute_app(Vec2::new(590.0, 8.0));
        // `FullyAlert`: he waits 0.42 s.
        let frames = watch_brute(&mut app, brute, 0.4);
        assert!(frames[1..].iter().all(|f| f.vel_x == 0.0), "{frames:?}");
        let start = frames.last().unwrap().feet.x;
        let frames = watch_brute(&mut app, brute, 3.0);
        let pace = (frames.last().unwrap().feet.x - start) / 3.0;
        assert!((21.0..27.0).contains(&pace), "{pace}");
        let walk = &frames[4..];
        assert!(walk.iter().all(|f| f.cell.1 == 1), "{walk:?}");
        let stands = |f: &BruteFrame| matches!(f.cell.0, 0 | 1 | 10 | 11);
        for pair in walk.windows(2) {
            // The first frame after a step still belongs to it.
            if stands(&pair[0]) == stands(&pair[1]) {
                let speeds = if stands(&pair[1]) {
                    0.0..=0.0
                } else {
                    25.0..=33.0
                };
                assert!(speeds.contains(&pair[1].vel_x), "{pair:?}");
            }
        }
    }

    /// `AlienBruteAI.DoAlertedThink` and `AlienBrute.Update`.
    #[test]
    fn a_brute_charges_past_the_hero_skids_and_rests() {
        let hero = Vec2::new(420.0, ABOVE_BRUTE);
        let (mut app, brute) = brute_app(hero);
        let frames = watch_brute(&mut app, brute, 6.0);
        let first = frames.iter().position(|f| f.cell.1 == 5).unwrap();
        let time = first as f32 / 60.0;
        assert!((0.4..0.5).contains(&time), "{time}");

        let charge: Vec<_> = frames[first..]
            .iter()
            .take_while(|f| f.cell.1 == 5)
            .collect();
        assert!(charge.iter().all(|f| f.facing == 1.0));
        assert_eq!(charge.iter().map(|f| f.vel_x).fold(0.0, f32::max), 160.0);
        assert!(charge[20].vel_x == 160.0, "{:?}", charge[20]);

        // `skidToHaltDecel`: from 66 px/s down by 100 px/s a second.
        let skid: Vec<_> = frames[first + charge.len()..]
            .iter()
            .take_while(|f| f.cell == (12, 2))
            .collect();
        assert!((38..=41).contains(&skid.len()), "{}", skid.len());
        assert!(
            skid[0].vel_x > 62.0 && skid[0].vel_x <= 66.0,
            "{:?}",
            skid[0]
        );
        assert!(skid[0].feet.x > hero.x, "{:?}", skid[0]);

        // He stands with his back to the hero and only then turns around.
        let after = &frames[first + charge.len() + skid.len()..];
        let rest = after.iter().take_while(|f| f.cell == (0, 0)).count();
        let total = (skid.len() + rest) as f32 / 60.0;
        assert!((0.73..=1.55).contains(&total), "{total}");
        assert!(after[..rest - 1].iter().all(|f| f.facing == 1.0));
        let next = &after[rest + 5];
        assert_eq!((next.facing, next.cell.1), (-1.0, 5), "{next:?}");
    }

    /// `AlienBrute.damageDelay`: only a charge hurts, and only after 0.3 s.
    #[test]
    fn a_brute_hurts_the_hero_only_in_a_charge() {
        let (mut app, brute) = brute_app(Vec2::new(340.0, 8.0));
        let frames = watch_brute(&mut app, brute, 2.0);
        let first = frames.iter().position(|f| f.cell.1 == 5).unwrap();
        assert!(frames[..first + 17].iter().all(|f| !f.hero_dead));

        let (mut app, brute) = brute_app(Vec2::new(390.0, 8.0));
        let frames = watch_brute(&mut app, brute, 2.0);
        let hit = frames.iter().find(|f| f.hero_dead).expect("the hero dies");
        // `HitLivingUnits`: 16 px in front of him, 7 px of reach, and the 8 px
        // of the hero, less the way of one frame or two.
        let gap = 390.0 - hit.feet.x;
        assert!((25.6..=31.0).contains(&gap), "{gap}");

        let (mut app, brute) = brute_app(Vec2::new(312.0, 8.0));
        let mut extra = app.world_mut().get_mut::<MookExtra>(brute).unwrap();
        extra.brute.on = true;
        extra.brute.rest = 9.0;
        let frames = watch_brute(&mut app, brute, 2.0);
        assert!(frames.iter().all(|f| !f.hero_dead), "a touch does no harm");
    }

    /// `AlienBrute.Update`: both rays, 25 px ahead at 10 and 23 px above the
    /// feet, do 15 damage.
    #[test]
    fn a_charging_brute_breaks_the_walls_in_his_way() {
        let hero = Vec2::new(460.0, ABOVE_BRUTE);
        let (mut app, brute) = brute_app(hero);
        // The wall is built after he has seen the hero.
        watch_brute(&mut app, brute, 0.3);
        for row in 1..=3 {
            app.world_mut().resource_mut::<TerrainGrid>().cells[row][24] = 1;
        }
        let frames = watch_brute(&mut app, brute, 1.6);
        let grid = app.world().resource::<TerrainGrid>();
        let column: Vec<u8> = (0..=3).map(|row| grid.cells[row][24]).collect();
        assert_eq!(column, [1, 0, 0, 1]);
        let at_wall = frames.iter().find(|f| f.feet.x > 384.0).unwrap();
        assert_eq!(at_wall.vel_x, 160.0, "{at_wall:?}");
    }

    /// `PolymorphicAI.DoIdleThink`: every second step is a wait of 0.3 to 1 s,
    /// the others go to another of the 5 cells around him.
    #[test]
    fn a_calm_enemy_walks_with_pauses_near_his_post() {
        for (kind, reach) in [(MookKind::Regular, 2.0), (MookKind::AlienBrute, 4.0)] {
            let (mut app, enemy) = enemy_on_floor(kind, 8.0, None, |_, _| {});
            let start = app.world().get::<Transform>(enemy).unwrap().translation.x;
            let (mut stood, mut pauses, mut longest, mut run) = (0, 0, 0, 0);
            let (mut left, mut right) = (0.0f32, 0.0f32);
            for _ in 0..60 * 60 {
                step(&mut app);
                let x = app.world().get::<Transform>(enemy).unwrap().translation.x;
                let still = app.world().get::<Mook>(enemy).unwrap().vel.x.abs() < 5.0;
                (left, right) = (left.min(x - start), right.max(x - start));
                run = if still { run + 1 } else { 0 };
                stood += usize::from(still);
                pauses += usize::from(run == 15);
                longest = longest.max(run);
            }
            assert!(pauses > 8, "{kind:?}: {pauses} pauses in a minute");
            assert!(
                (700..2900).contains(&stood),
                "{kind:?} stood {stood} frames"
            );
            assert!(longest < 500, "{kind:?} stood {longest} frames at once");
            // Half a cell to the centre of his own one, and the way to stop.
            let edge = reach * TILE + 16.0;
            assert!(left < -20.0 && left > -edge, "{kind:?} {left}");
            assert!(right > 20.0 && right < edge, "{kind:?} {right}");
        }
    }

    /// `zOffset`: 0.05 of the hero against at least 0.08 of a mook, and more is
    /// farther from the camera.
    #[test]
    fn enemies_are_drawn_behind_the_hero() {
        let mut app = App::new();
        app.init_resource::<DoodadSprites>();
        // The depth runs through all its steps.
        app.add_systems(
            Update,
            |mut commands: Commands, sprites: Res<DoodadSprites>| {
                for _ in 0..500 {
                    spawn_mook_with_vel(
                        &mut commands,
                        &sprites,
                        Vec2::ZERO,
                        Vec2::ZERO,
                        MookKind::BigGuy,
                        true,
                        false,
                    );
                }
            },
        );
        app.update();
        let world = app.world_mut();
        let nearest = world
            .query::<&Transform>()
            .iter(world)
            .map(|tf| tf.translation.z)
            .fold(f32::MIN, f32::max);
        // Up to 0.5 behind him are his clone and the mook on his back.
        assert!(nearest < crate::player::Z_PLAYER - 0.5, "{nearest}");
    }

    /// `AlienBrute.HeadCollision` of a steel block: `blindTime` 1.2 s and a
    /// wait of 1.6 s.
    #[test]
    fn steel_throws_a_charging_brute_back_and_dazes_him() {
        let hero = Vec2::new(460.0, ABOVE_BRUTE);
        let (mut app, brute) = brute_app(hero);
        watch_brute(&mut app, brute, 0.3);
        for row in 1..=3 {
            app.world_mut().resource_mut::<TerrainGrid>().cells[row][24] = 13;
        }
        let frames = watch_brute(&mut app, brute, 4.0);
        let hit = frames.iter().position(|f| f.vel_x == -70.0).unwrap();
        // The face of the wall is at 376, and he is 24 px wide on each side.
        let nearest = frames.iter().map(|f| f.feet.x).fold(0.0, f32::max);
        assert!((349.0..=352.1).contains(&nearest), "{nearest}");
        let dazed = frames[hit + 1..]
            .iter()
            .take_while(|f| f.cell.1 != 5)
            .count();
        assert!((94..=98).contains(&dazed), "{dazed}");
        let grid = app.world().resource::<TerrainGrid>();
        assert!((1..=3).all(|row| grid.cells[row][24] == 13));
    }

    /// `Map.HitLivingUnits(-15)` hurts everybody but the brute himself.
    #[test]
    fn a_charging_brute_kills_the_enemies_in_his_way() {
        let hero = Vec2::new(460.0, ABOVE_BRUTE);
        let (mut app, brute) = brute_app(hero);
        // The second one stands on a block above the way.
        app.world_mut().resource_mut::<TerrainGrid>().cells[3][25] = 1;
        let [near, high] = [8.0, 56.0].map(|y| {
            let mook = Mook {
                vel: Vec2::ZERO,
                facing: -1.0,
                grounded: true,
                frame: 0,
                frame_counter: 0.0,
                gun_frame: 0,
                fire_timer: 9.0,
                fire_anim: 0.0,
                alive: true,
                gun: Entity::PLACEHOLDER,
                stun: 9.0,
            };
            let extra = MookExtra { hp: 3, ..default() };
            app.world_mut()
                .spawn((
                    mook,
                    extra,
                    Sprite::default(),
                    Transform::from_xyz(400.0, y + SPRITE_OFFSET_Y, 0.0),
                ))
                .id()
        });
        watch_brute(&mut app, brute, 1.6);
        assert!(app.world().get_entity(near).is_err());
        assert!(app.world().get_entity(high).is_ok());
        assert_eq!(app.world().get::<MookExtra>(brute).unwrap().hp, 100);
    }

    /// `AlienBrute.Land`: he rests after a hard landing and dies only of a
    /// fall of 81 px.
    #[test]
    fn a_brute_survives_a_fall_of_four_blocks() {
        for (feet_y, survives) in [(72.0, true), (104.0, false)] {
            let (mut app, brute) = enemy_on_floor(MookKind::AlienBrute, feet_y, None, |_, ex| {
                ex.hp = 100;
            });
            let mut landed = vec![];
            for _ in 0..60 {
                step(&mut app);
                if app.world().get_entity(brute).is_err() {
                    break;
                }
                if app.world().get::<Mook>(brute).unwrap().grounded {
                    landed.push(body_cell(&app, brute));
                }
            }
            assert_eq!(app.world().get_entity(brute).is_ok(), survives, "{feet_y}");
            if survives {
                landed.dedup();
                let crouch: Vec<_> = (12..18).map(|col| (col, 2)).collect();
                assert_eq!(landed[..6], crouch);
            }
        }
    }

    /// `SkinnedMook.FallDamage` begins at 750 px/s, which no fall reaches.
    #[test]
    fn a_skinless_mook_survives_every_fall() {
        for (kind, survives) in [(MookKind::Skinless, true), (MookKind::Regular, false)] {
            let (mut app, mook) = enemy_on_floor(kind, 160.0, None, |_, _| {});
            for _ in 0..90 {
                step(&mut app);
            }
            assert_eq!(app.world().get_entity(mook).is_ok(), survives, "{kind:?}");
        }
    }

    /// `MookTrooper.SetGunSprite`: the weapon is carried upright, comes down
    /// in six frames after the alert, and then follows the usual rows.
    #[test]
    fn a_trooper_carries_the_weapon_upright_until_he_sees_a_hero() {
        for kind in [MookKind::Regular, MookKind::Bazooka] {
            let (mut app, enemy) = enemy_on_floor(kind, 8.0, None, |_, _| {});
            step(&mut app);
            assert_eq!(gun_cell(&app, enemy), Some((0, 2)), "{kind:?}");
            for _ in 0..30 {
                step(&mut app);
                let (col, row) = body_cell(&app, enemy);
                assert_eq!(row, 1, "{kind:?} runs");
                assert_eq!(gun_cell(&app, enemy), Some((col, 2)), "{kind:?}");
            }
            let (player, tf) = test_player(Vec2::new(420.0, 8.0));
            app.world_mut().spawn((player, tf, Sprite::default()));
            let mut cells = vec![];
            for _ in 0..60 {
                step(&mut app);
                let cell = gun_cell(&app, enemy).unwrap();
                if cell.1 != 2 && cells.last() != Some(&cell) {
                    cells.push(cell);
                }
            }
            let lowering: Vec<_> = (1..=6).map(|col| (col, 3)).collect();
            assert_eq!(cells[..6], lowering, "{kind:?}");
            assert!(cells[6..].iter().all(|cell| cell.1 < 2), "{cells:?}");
        }
    }

    /// `SkinnedMook.UseFire` and `MookRiotShield.FireWeapon` are empty: they
    /// notice the hero but never shoot.
    #[test]
    fn skinless_and_shield_mooks_never_shoot() {
        for (kind, shoots) in [
            (MookKind::Regular, true),
            (MookKind::RiotShield, false),
            (MookKind::Skinless, false),
        ] {
            let hero = Some(Vec2::new(420.0, 8.0));
            let (mut app, enemy) = enemy_on_floor(kind, 8.0, hero, |mook, ex| {
                mook.fire_timer = 0.0;
                ex.has_shield = true;
            });
            let (mut bullets, mut flashes, mut bubbles) = (0, 0, 0);
            for _ in 0..90 {
                step(&mut app);
                flashes += i32::from(app.world().get::<Mook>(enemy).unwrap().gun_frame > 0);
                let mut shots = app.world_mut().query::<&EnemyBullet>();
                bullets = bullets.max(shots.iter(app.world()).count());
                bubbles += app
                    .world_mut()
                    .resource_mut::<Messages<VfxEvent>>()
                    .drain()
                    .filter(|event| matches!(event, VfxEvent::AlertBubble { .. }))
                    .count();
            }
            assert_eq!((bullets > 0, flashes > 0), (shoots, shoots), "{kind:?}");
            assert_eq!(bubbles, 1, "{kind:?} notices the hero once");
        }
    }

    /// Fastest horizontal movement of one enemy in px/s.
    fn top_speed(app: &mut App, enemy: Entity) -> f32 {
        let mut top = 0.0_f32;
        for _ in 0..40 {
            let x = app.world().get::<Transform>(enemy).unwrap().translation.x;
            step(app);
            let moved = app.world().get::<Transform>(enemy).unwrap().translation.x - x;
            top = top.max(moved.abs() * 60.0);
        }
        top
    }

    /// `speed` of the enemy prefabs and its changes in `AnimateRunning`.
    #[test]
    fn enemies_move_at_the_speeds_of_the_original() {
        for (kind, calm, alerted, scared) in [
            (MookKind::Regular, 70.0, 70.0, 70.0),
            (MookKind::RiotShield, 70.0, 70.0, 70.0),
            (MookKind::Grenadier, 70.0, 70.0, 70.0),
            (MookKind::Bazooka, 70.0, 70.0, 70.0),
            (MookKind::Jetpack, 70.0, 70.0, 70.0),
            (MookKind::BigGuy, 40.0, 40.0, 40.0),
            (MookKind::Scout, 80.0, 80.0, 80.0),
            (MookKind::Suicide, 90.0, 140.0, 90.0),
            (MookKind::Skinless, 90.0, 140.0, 90.0),
            (MookKind::Dog, 100.0, 155.0, 70.0),
            (MookKind::MegaDog, 100.0, 155.0, 70.0),
            (MookKind::AlienFaceHugger, 90.0, 135.0, 63.0),
            (MookKind::AlienXenomorph, 90.0, 120.0, 63.0),
            (MookKind::AlienMelter, 45.0, 150.0, 31.5),
            (MookKind::AlienMosquito, 60.0, 79.8, 60.0),
        ] {
            let hero = Some(Vec2::new(470.0, 8.0));
            for (state, hero, panic, speed) in [
                ("calm", None, 0.0, calm),
                ("alerted", hero, 0.0, alerted),
                ("scared", None, 5.0, scared),
            ] {
                let (mut app, enemy) = enemy_on_floor(kind, 8.0, hero, |_, ex| ex.panic = panic);
                walk_on(&mut app, enemy);
                if kind == MookKind::AlienMelter {
                    // He curls up for the first half of a second.
                    (0..30).for_each(|_| step(&mut app));
                }
                let top = top_speed(&mut app, enemy);
                assert!((top - speed).abs() < 0.1, "{state} {kind:?}: {top}");
            }
        }
    }

    /// `RunGroundFriction`: a mook who stops does not slide on.
    #[test]
    fn an_alerted_mook_stops_without_sliding() {
        let hero = Some(Vec2::new(420.0, 8.0));
        let (mut app, enemy) = enemy_on_floor(MookKind::Regular, 8.0, hero, |_, _| {});
        for _ in 0..120 {
            step(&mut app);
        }
        // He stops 64 px before the hero.
        let x = app.world().get::<Transform>(enemy).unwrap().translation.x;
        assert!((356.0..360.0).contains(&x), "{x}");
    }

    /// `Mook.AddSpeedLeft`: 40 % of the speed under a parachute.
    #[test]
    fn a_parachute_slows_the_enemy_down() {
        let hero = Some(Vec2::new(420.0, 60.0));
        let (mut app, enemy) = enemy_on_floor(MookKind::Regular, 90.0, hero, |_, _| {});
        let canopy = app.world_mut().spawn_empty().id();
        app.world_mut()
            .get_mut::<MookExtra>(enemy)
            .unwrap()
            .parachute = Some(canopy);
        let top = top_speed(&mut app, enemy);
        assert!((top - 28.0).abs() < 0.1, "{top}");
    }

    /// `SkinlessMookAI.DoAlertedThink`: always one more column towards the
    /// hero, so he runs past the hero and comes back.
    #[test]
    fn a_skinless_mook_runs_to_and_fro_at_the_hero() {
        for wall in [false, true] {
            let hero = 420.0;
            let feet = Some(Vec2::new(hero, 8.0));
            let (mut app, enemy) = enemy_on_floor(MookKind::Skinless, 8.0, feet, |_, _| {});
            if wall {
                let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
                grid.cells[1][28] = 1;
            }
            let mut offsets = vec![];
            for _ in 0..600 {
                step(&mut app);
                let x = app.world().get::<Transform>(enemy).unwrap().translation.x;
                offsets.push(x - hero);
            }
            let arrived = offsets.iter().position(|x| x.abs() < 8.0).unwrap();
            let near = &offsets[arrived..];
            assert!(near.iter().all(|x| x.abs() < 26.0), "wall: {wall}");
            let passes = near.windows(2).filter(|w| w[0] * w[1] < 0.0).count();
            assert!(passes >= 4, "{passes} passes, wall: {wall}");
        }
    }

    /// `MookBigGuy` and `SkinnedMook` are no troopers: rows 0 and 1 only.
    #[test]
    fn the_bruiser_keeps_the_minigun_level() {
        for kind in [MookKind::BigGuy, MookKind::Skinless] {
            let (mut app, enemy) = enemy_on_floor(kind, 8.0, None, |_, _| {});
            for _ in 0..30 {
                step(&mut app);
                let (col, row) = body_cell(&app, enemy);
                assert_eq!(gun_cell(&app, enemy), Some((col, row)), "{kind:?}");
            }
        }
    }

    /// The gun sprite of the bruiser is 36 px wide and 4 px ahead of the body.
    #[test]
    fn the_minigun_is_cut_and_placed_as_in_the_prefab() {
        for facing in [1.0, -1.0] {
            let (mut app, enemy) = enemy_on_floor(MookKind::BigGuy, 8.0, None, |mook, _| {
                mook.facing = facing;
                mook.stun = 9.0;
            });
            step(&mut app);
            let gun = app.world().get::<Mook>(enemy).unwrap().gun;
            let rect = app.world().get::<Sprite>(gun).unwrap().rect.unwrap();
            assert_eq!(rect.size(), Vec2::new(36.0, 32.0));
            let gun_pos = app.world().get::<Transform>(gun).unwrap().translation;
            let body_pos = app.world().get::<Transform>(enemy).unwrap().translation;
            assert_eq!(
                (gun_pos - body_pos).truncate(),
                Vec2::new(facing * 4.0, 0.0)
            );
        }
    }

    /// `FireWeapon` sets `gunFrame = 3`; `RunGun` counts it down every 0.0334 s.
    #[test]
    fn a_shot_plays_the_gun_frames() {
        let hero = Some(Vec2::new(420.0, 8.0));
        let (mut app, enemy) = enemy_on_floor(MookKind::Regular, 8.0, hero, |mook, _| {
            mook.fire_timer = 0.0;
        });
        let mut cells = vec![];
        for _ in 0..8 {
            step(&mut app);
            cells.push(gun_cell(&app, enemy).unwrap());
        }
        let shots: Vec<_> = cells.iter().filter(|c| c.1 == 0 && c.0 > 0).collect();
        assert_eq!(
            shots,
            [
                &(3, 0),
                &(3, 0),
                &(3, 0),
                &(2, 0),
                &(2, 0),
                &(1, 0),
                &(1, 0)
            ]
        );
        // The shot also ends the lowering of the weapon.
        assert!(cells.iter().all(|c| c.1 < 2), "{cells:?}");
    }

    /// `AnimateActualJumpingFrames`: body cells and the lift of the arms.
    #[test]
    fn airborne_enemies_use_the_jump_cells() {
        for (vel, cols, lift) in [
            (Vec2::new(0.0, 200.0), 6..9, 0.0),
            (Vec2::new(0.0, -20.0), 9..12, 1.0),
            (Vec2::new(0.0, -200.0), 9..12, 2.0),
        ] {
            let (mut app, enemy) = enemy_on_floor(MookKind::Regular, 100.0, None, |mook, _| {
                mook.vel = vel;
                mook.stun = 9.0;
            });
            step(&mut app);
            let (col, row) = body_cell(&app, enemy);
            assert!(cols.contains(&col) && row == 2, "{vel}: {col}, {row}");
            let gun = app.world().get::<Mook>(enemy).unwrap().gun;
            let gun_y = app.world().get::<Transform>(gun).unwrap().translation.y;
            let body_y = app.world().get::<Transform>(enemy).unwrap().translation.y;
            assert_eq!(gun_y - body_y, lift, "{vel}");
        }
    }

    #[test]
    fn an_enemy_raises_the_alarm_once_when_it_sees_a_hero() {
        for kind in [MookKind::Regular, MookKind::BigGuy, MookKind::Grenadier] {
            let hero = Some(Vec2::new(420.0, 8.0));
            let (mut app, _) = enemy_on_floor(kind, 8.0, hero, |_, _| {});
            let mut alarms = (0, 0);
            for _ in 0..30 {
                step(&mut app);
                let world = app.world_mut();
                alarms.0 += world
                    .resource_mut::<Messages<Sfx>>()
                    .drain()
                    .filter(|sound| *sound == Sfx::MookAlert)
                    .count();
                alarms.1 += world
                    .resource_mut::<Messages<VfxEvent>>()
                    .drain()
                    .filter(|ev| matches!(ev, VfxEvent::AlertBubble { .. }))
                    .count();
            }
            assert_eq!(alarms, (1, 1), "{kind:?}");
        }
    }

    #[test]
    fn dogs_aliens_and_frightened_or_charging_mooks_kick_no_dust() {
        for kind in [
            MookKind::Dog,
            MookKind::MegaDog,
            MookKind::AlienFaceHugger,
            MookKind::AlienXenomorph,
            MookKind::AlienBrute,
            MookKind::AlienMelter,
            MookKind::AlienMosquito,
            MookKind::Jetpack,
        ] {
            let dust = enemy_dust(kind, 8.0, None, |_, _| {});
            assert!(dust.is_empty(), "{kind:?}: {dust:?}");
        }
        let panic = enemy_dust(MookKind::Regular, 8.0, None, |_, ex| ex.panic = 9.0);
        assert!(panic.is_empty(), "{panic:?}");
        let burning = enemy_dust(MookKind::Regular, 8.0, None, |_, ex| ex.burning = 9.0);
        assert!(burning.is_empty(), "{burning:?}");
        let hero = Some(Vec2::new(700.0, 8.0));
        let charge = enemy_dust(MookKind::Suicide, 8.0, hero, |_, ex| {
            ex.suicide_armed = true;
            ex.suicide_timer = 9.0;
        });
        assert!(charge.is_empty(), "{charge:?}");
    }

    #[test]
    fn a_falling_enemy_raises_landing_dust() {
        let land = |feet_y| {
            enemy_dust(MookKind::Regular, feet_y, None, |mook, _| {
                mook.stun = 9.0;
            })
        };
        let dust = land(40.0);
        assert_eq!(dust.len(), 1, "{dust:?}");
        assert_eq!(dust[0].0, DustKind::Land);
        assert!((dust[0].1.y - 8.0).abs() < 0.01);
        assert!(land(9.0).is_empty(), "a 1 px drop is below 70 px/s");
    }

    #[test]
    fn a_leaping_dog_raises_jump_dust() {
        let hero = Some(Vec2::new(335.0, 8.0));
        let dust = enemy_dust(MookKind::Dog, 8.0, hero, |_, _| {});
        assert_eq!(dust[0].0, DustKind::Jump, "{dust:?}");
        assert!((dust[0].1.y - 8.0).abs() < 0.01);
    }

    #[test]
    fn a_running_satan_kicks_dust_on_every_second_frame() {
        let mut grid = TerrainGrid {
            width: 60,
            height: 8,
            cells: vec![vec![0; 60]; 8],
            back: vec![vec![0; 60]; 8],
            ..default()
        };
        grid.cells[0].fill(1);
        let mut app = App::new();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(grid);
        app.add_message::<Sfx>();
        app.add_message::<VfxEvent>();
        app.world_mut().spawn((
            PureEvil {
                health: 1,
                alive: true,
                vel_y: 0.0,
                anim_counter: 0.0,
            },
            SatanAi {
                panic_timer: 5.0,
                flee_dir: 1.0,
                fade_in_frames: 0,
                ..SatanAi::new(300.0)
            },
            Transform::from_xyz(300.0, 8.0 + SPRITE_OFFSET_Y, 0.0),
            Sprite::default(),
        ));
        app.add_systems(Update, update_pure_evil);
        let mut dust = 0;
        for _ in 0..60 {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(Duration::from_secs_f64(1.0 / 60.0));
            app.update();
            dust += app
                .world_mut()
                .resource_mut::<Messages<VfxEvent>>()
                .drain()
                .filter(|ev| matches!(ev, VfxEvent::Dust { .. }))
                .count();
        }
        // 0.044455 s per frame: about 11 puffs per second.
        assert!((10..=12).contains(&dust), "dust={dust}");
    }

    #[test]
    fn barrel_explosion_kills_player_while_own_explosion_only_knocks_self() {
        let mut grid = TerrainGrid {
            width: 10,
            height: 6,
            cells: vec![vec![0; 10]; 6],
            back: vec![vec![0; 10]; 6],
            ..default()
        };
        grid.cells[0].fill(1);

        // 1) Own Explosion (rocket/grenade) knocks the hero upward & away without killing!
        let mut app = App::new();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(grid.clone());
        app.insert_resource(crate::player::ActiveSpecialBuffs::default());
        app.add_message::<crate::player::Explosion>();
        app.add_message::<crate::player::EnemyExplosion>();
        let (player, ptf) = test_player(Vec2::new(64.0, 8.0));
        let pe = app
            .world_mut()
            .spawn((
                player,
                ptf,
                Sprite::default(),
                PlayerLife {
                    dead: false,
                    timer: 0.0,
                    invuln: 0.0,
                    hit_applied: false,
                },
            ))
            .id();
        app.add_systems(Update, update_enemy_bullets);
        app.world_mut()
            .resource_mut::<Messages<crate::player::Explosion>>()
            .write(crate::player::Explosion {
                pos: Vec2::new(50.0, 8.0),
                radius: 48.0,
                damage: 25,
            });
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f64(1.0 / 60.0));
        app.update();
        assert!(
            !app.world().get::<PlayerLife>(pe).unwrap().dead,
            "player's own explosion must NOT kill hero in Campaign (`DoesPlayerNumDamage`)"
        );
        let p = app.world().get::<Player>(pe).unwrap();
        assert!(
            p.vel.x > 30.0 && p.vel.y > 150.0 && !p.grounded,
            "player's own explosion must launch hero via knockSelf (vel={:?}, grounded={})",
            p.vel,
            p.grounded
        );

        // 2) BarrelExplosion emits EnemyExplosion (`BarrelBlock.cs:131`) and kills hero in range!
        let mut app2 = App::new();
        app2.insert_resource(Time::<()>::default());
        app2.insert_resource(grid);
        app2.insert_resource(crate::player::ActiveSpecialBuffs::default());
        app2.add_message::<crate::player::Explosion>();
        app2.add_message::<crate::player::EnemyExplosion>();
        app2.add_message::<VfxEvent>();
        let (player2, ptf2) = test_player(Vec2::new(64.0, 8.0));
        let pe2 = app2
            .world_mut()
            .spawn((
                player2,
                ptf2,
                Sprite::default(),
                PlayerLife {
                    dead: false,
                    timer: 0.0,
                    invuln: 0.0,
                    hit_applied: false,
                },
            ))
            .id();
        app2.world_mut().spawn((
            crate::player::BarrelExplosion { variant: 0 },
            Transform::from_xyz(52.0, 8.0, 0.0),
        ));
        app2.add_systems(
            Update,
            (
                crate::player::update_barrel_explosions,
                update_enemy_bullets,
            )
                .chain(),
        );
        app2.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f64(1.0 / 60.0));
        app2.update();
        assert!(
            app2.world().get::<PlayerLife>(pe2).unwrap().dead,
            "exploding barrel within range must kill vulnerable hero (`BarrelBlock.cs:131`)"
        );
    }

    /// `SuicideAI.GetInput`: a scared bomber runs away with the burning fuse and
    /// turns at a wall, which shortens the fuse only during the attack.
    #[test]
    fn a_scared_bomber_runs_away_with_the_burning_fuse() {
        let mut app = App::new();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(TerrainGrid {
            width: 20,
            height: 4,
            cells: vec![vec![2; 20], vec![0; 20], vec![0; 20], vec![0; 20]],
            back: vec![vec![0; 20]; 4],
            ..Default::default()
        });
        app.world_mut().resource_mut::<TerrainGrid>().cells[1][15] = 2;
        app.insert_resource(DoodadSprites::default());
        app.add_message::<Sfx>();
        app.add_message::<VfxEvent>();
        let (player, tf) = test_player(Vec2::new(150.0, 8.0));
        app.world_mut().spawn((player, tf, Sprite::default()));
        let bomber = {
            let mut cmds = app.world_mut().commands();
            spawn_mook_entity(
                &mut cmds,
                &DoodadSprites::default(),
                Vec2::new(200.0, 8.0),
                MookKind::Suicide,
                false,
                true,
            )
        };
        app.world_mut().flush();
        {
            let mut extra = app.world_mut().get_mut::<MookExtra>(bomber).unwrap();
            extra.suicide_armed = true;
            extra.suicide_timer = 4.0;
            extra.panic = 9.0;
            extra.panic_dir = 1.0;
        }
        app.add_systems(
            Update,
            (
                |mut t: ResMut<Time>| t.advance_by(Duration::from_secs_f64(1.0 / 60.0)),
                update_mooks,
            )
                .chain(),
        );
        let mut farthest = 0.0_f32;
        for _ in 0..60 {
            app.update();
            farthest = farthest.max(app.world().get::<Transform>(bomber).unwrap().translation.x);
        }
        assert!(farthest > 220.0, "{farthest}");
        let extra = app.world().get::<MookExtra>(bomber).unwrap();
        assert_eq!(extra.panic_dir, -1.0, "turned at the wall");
        assert!((extra.suicide_timer - 3.0).abs() < 0.05, "{extra:?}");
    }

    /// `Brominator.Damage`: the metal hero scares the dog that bites him.
    #[test]
    fn a_dog_that_bites_the_metal_brominator_runs_away() {
        for metal in [true, false] {
            let mut app = App::new();
            app.insert_resource(Time::<()>::default());
            app.insert_resource(TerrainGrid {
                width: 20,
                height: 4,
                cells: vec![vec![2; 20], vec![0; 20], vec![0; 20], vec![0; 20]],
                back: vec![vec![0; 20]; 4],
                ..Default::default()
            });
            app.insert_resource(DoodadSprites::default());
            app.insert_resource(crate::player::ActiveSpecialBuffs {
                metal_timer: if metal { 5.0 } else { 0.0 },
                ..Default::default()
            });
            app.add_message::<Sfx>();
            app.add_message::<VfxEvent>();
            let (player, tf) = test_player(Vec2::new(160.0, 8.0));
            app.world_mut().spawn((player, tf, Sprite::default()));
            let dog = {
                let mut cmds = app.world_mut().commands();
                spawn_mook_entity(
                    &mut cmds,
                    &DoodadSprites::default(),
                    Vec2::new(180.0, 8.0),
                    MookKind::Dog,
                    false,
                    true,
                )
            };
            app.world_mut().flush();
            app.add_systems(
                Update,
                (
                    |mut t: ResMut<Time>| t.advance_by(Duration::from_secs_f64(1.0 / 60.0)),
                    update_mooks,
                )
                    .chain(),
            );
            let mut fright = (0.0, 0.0);
            for _ in 0..30 {
                app.update();
                let extra = app.world().get::<MookExtra>(dog).unwrap();
                if extra.panic > fright.0 {
                    fright = (extra.panic, extra.panic_dir);
                }
            }
            // The dog jumps to the left and runs back to the right.
            assert_eq!(fright, if metal { (2.0, 1.0) } else { (0.0, 0.0) });
        }
    }

    #[test]
    fn big_guy_fires_rapid_minigun_burst_and_dog_leaps_to_bite_hero() {
        let mk_grid = || -> TerrainGrid {
            let mut cells = vec![vec![0u8; 20]; 10];
            cells[0].fill(1);
            TerrainGrid {
                width: 20,
                height: 10,
                cells,
                back: vec![vec![0u8; 20]; 10],
                ..default()
            }
        };
        // 1) MookBigGuy (`variation = 3`, `25 HP`) fires rapid 0.07 s minigun rounds.
        let mut app = App::new();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(mk_grid());
        app.insert_resource(DoodadSprites::default());
        app.add_message::<Sfx>();
        app.add_message::<VfxEvent>();
        let (player, ptf) = test_player(Vec2::new(40.0, 8.0));
        app.world_mut().spawn((
            player,
            ptf,
            Sprite::default(),
            PlayerLife {
                dead: false,
                timer: 0.0,
                invuln: 5.0,
                hit_applied: false,
            },
        ));
        let sprites = DoodadSprites::default();
        let big = {
            let mut cmds = app.world_mut().commands();
            spawn_mook_entity(
                &mut cmds,
                &sprites,
                Vec2::new(140.0, 8.0),
                MookKind::BigGuy,
                false,
                true,
            )
        };
        app.world_mut().flush();
        assert_eq!(app.world().get::<MookExtra>(big).unwrap().hp, 25);
        app.add_systems(
            Update,
            (
                |mut t: ResMut<Time>| t.advance_by(Duration::from_secs_f64(1.0 / 60.0)),
                update_mooks,
            )
                .chain(),
        );
        for _ in 0..45 {
            app.update();
        }
        let bullets = app
            .world_mut()
            .query::<&EnemyBullet>()
            .iter(app.world())
            .count();
        assert!(
            bullets >= 4,
            "MookBigGuy should fire a rapid minigun burst (got {bullets})"
        );

        // 2) MookDog (`variation = 5`) leaps toward hero and kills on bite contact.
        let mut app2 = App::new();
        app2.insert_resource(Time::<()>::default());
        app2.insert_resource(mk_grid());
        app2.insert_resource(DoodadSprites::default());
        app2.add_message::<Sfx>();
        app2.add_message::<VfxEvent>();
        let (player2, ptf2) = test_player(Vec2::new(60.0, 8.0));
        let pe2 = app2
            .world_mut()
            .spawn((
                player2,
                ptf2,
                Sprite::default(),
                PlayerLife {
                    dead: false,
                    timer: 0.0,
                    invuln: 0.0,
                    hit_applied: false,
                },
            ))
            .id();
        let dog = {
            let mut cmds = app2.world_mut().commands();
            spawn_mook_entity(
                &mut cmds,
                &sprites,
                Vec2::new(92.0, 8.0),
                MookKind::Dog,
                false,
                true,
            )
        };
        app2.world_mut().flush();
        app2.add_systems(
            Update,
            (
                |mut t: ResMut<Time>| t.advance_by(Duration::from_secs_f64(1.0 / 60.0)),
                update_mooks,
            )
                .chain(),
        );
        let mut leaped = false;
        for _ in 0..35 {
            app2.update();
            if app2.world().get::<Mook>(dog).is_some_and(|m| !m.grounded) {
                leaped = true;
            }
        }
        assert!(leaped, "MookDog should leap during attack lunge");
        assert!(
            app2.world().get::<PlayerLife>(pe2).unwrap().dead,
            "MookDog lunge bite must kill vulnerable hero"
        );
    }

    #[test]
    fn riot_shield_mook_blocks_frontal_bullets_and_disarms_on_melee() {
        let mut cells = vec![vec![0u8; 20]; 10];
        cells[0].fill(1);
        let grid = TerrainGrid {
            width: 20,
            height: 10,
            cells,
            back: vec![vec![0u8; 20]; 10],
            ..default()
        };
        let mut app = App::new();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(crate::terrain::TerrainHealth::from_grid(&grid));
        app.insert_resource(grid);
        app.insert_resource(crate::terrain::TerrainDirty::default());
        app.insert_resource(DoodadSprites::default());
        app.add_message::<crate::player::Explosion>();
        app.add_message::<Sfx>();
        app.add_message::<VfxEvent>();
        let sprites = DoodadSprites::default();
        let riot = {
            let mut cmds = app.world_mut().commands();
            spawn_mook_entity(
                &mut cmds,
                &sprites,
                Vec2::new(100.0, 8.0),
                MookKind::RiotShield,
                false,
                true,
            )
        };
        app.world_mut().flush();
        // Mook faces left (-1.0); fire a bullet moving right (+400.0) into its front shield.
        app.world_mut().spawn((
            crate::player::Bullet {
                vel: Vec2::new(400.0, 0.0),
                life: 0.5,
                anim_time: 0.0,
                hit_cooldown: 0.0,
                pierce_left: 1,
                def: crate::assets::bro_defs::BROS[0].projectile,
            },
            Transform::from_xyz(98.0, 8.0 + SPRITE_OFFSET_Y, 0.0),
        ));
        app.add_systems(Update, resolve_doodad_hits);
        app.update();
        let ex = app.world().get::<MookExtra>(riot).unwrap();
        assert_eq!(ex.hp, 3, "frontal bullet must be blocked by riot shield");
        assert!(ex.has_shield);
        assert!(ex.shield_damage > 0);

        // Melee StrikeBox disarms the shield!
        app.world_mut().spawn((
            crate::player::Bullet {
                vel: Vec2::new(100.0, 0.0),
                life: 0.1,
                anim_time: 0.0,
                hit_cooldown: 0.0,
                pierce_left: 1,
                def: crate::assets::bro_defs::BROS[0].projectile,
            },
            crate::player::StrikeBox {
                tag: "melee",
                half: Vec2::splat(10.0),
                force: Vec2::new(120.0, 0.0),
            },
            Transform::from_xyz(98.0, 8.0 + SPRITE_OFFSET_Y, 0.0),
        ));
        app.update();
        let ex2 = app.world().get::<MookExtra>(riot).unwrap();
        assert!(!ex2.has_shield, "melee hit must disarm riot shield");
    }

    #[test]
    fn grenadier_bazooka_and_jetpack_mooks_use_authentic_attacks_and_hover() {
        let mut cells = vec![vec![0u8; 24]; 12];
        cells[0].fill(1);
        let grid = TerrainGrid {
            width: 24,
            height: 12,
            cells,
            back: vec![vec![0u8; 24]; 12],
            ..default()
        };
        let mut app = App::new();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(grid);
        app.insert_resource(DoodadSprites::default());
        app.add_message::<Sfx>();
        app.add_message::<VfxEvent>();
        let (player, ptf) = test_player(Vec2::new(40.0, 8.0));
        app.world_mut().spawn((
            player,
            ptf,
            Sprite::default(),
            PlayerLife {
                dead: false,
                timer: 0.0,
                invuln: 5.0,
                hit_applied: false,
            },
        ));
        let sprites = DoodadSprites::default();
        let jetpack_e = {
            let mut cmds = app.world_mut().commands();
            spawn_mook_entity(
                &mut cmds,
                &sprites,
                Vec2::new(150.0, 8.0),
                MookKind::Grenadier,
                false,
                true,
            );
            spawn_mook_entity(
                &mut cmds,
                &sprites,
                Vec2::new(170.0, 8.0),
                MookKind::Bazooka,
                false,
                true,
            );
            spawn_mook_entity(
                &mut cmds,
                &sprites,
                Vec2::new(130.0, 8.0),
                MookKind::Jetpack,
                false,
                true,
            )
        };
        app.world_mut().flush();
        app.add_systems(
            Update,
            (
                |mut t: ResMut<Time>| t.advance_by(Duration::from_secs_f64(1.0 / 60.0)),
                update_mooks,
            )
                .chain(),
        );
        for _ in 0..35 {
            app.update();
        }
        assert!(
            app.world_mut()
                .query::<&crate::enemies::EnemyBomb>()
                .iter(app.world())
                .count()
                >= 1,
            "MookGrenadier lobbed EnemyBomb"
        );
        assert!(
            app.world_mut()
                .query::<&crate::enemies::EnemyRocket>()
                .iter(app.world())
                .count()
                >= 1,
            "MookBazooka fired EnemyRocket"
        );
        assert!(
            app.world_mut()
                .query::<&EnemyBullet>()
                .iter(app.world())
                .count()
                >= 1,
            "MookJetpack fired aimed bullets"
        );
        let jp_y = app
            .world()
            .get::<Transform>(jetpack_e)
            .unwrap()
            .translation
            .y
            - SPRITE_OFFSET_Y;
        assert!(jp_y > 28.0, "MookJetpack hovered above ground: y={jp_y}");
    }
}
