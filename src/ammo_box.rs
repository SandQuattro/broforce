//! Special ammo and Covert Mission supply drops out of broken crates
//! (`Pickupable.cs`, `CrateBlock.cs`, `PickupableController.cs`).

use std::path::Path;

use bevy::prelude::*;

use crate::assets::bro_defs::BroDef;
use crate::assets::{read_rgba_file, rgba_to_image};
use crate::audio::{Sfx, emit_sfx};
use crate::doodads::{DoodadSprites, feet_of, frame_rect};
use crate::flame_worm::enemy_step;
use crate::hanging::{cell_of, chance};
use crate::parallax::TILE;
use crate::player::bros::brolander;
use crate::player::flex::FlexPower;
use crate::player::{
    ActiveBroDef, ActiveSpecialBuffs, Player, PlayerFeedback, PlayerIntro, PlayerLife,
    SPRITE_OFFSET_Y, starting_ammo,
};
use crate::terrain::{AMMO_CRATE, FLEX_CRATE_BASE, SUPPLY_CRATE_BASE, TerrainGrid};
use crate::vfx::{DustKind, VfxEvent, emit_vfx, puff_dust};
use crate::villagers::{AMMO_FULL, Bubble, RISING, Z_BUBBLE, spawn_bubble};

const CELL: f32 = 16.0;
const FRAMES: usize = 6;
const FRAME_TIME: f32 = 0.099;
const RADIUS: f32 = 8.0;
/// `collectionRadius` and the `range` of `PickupPickupables`.
const REACH: f32 = 8.0 + 4.0;
/// `pickupDelay`.
const DELAY: f32 = 0.3;
const LAUNCH: f32 = 200.0;
const GRAVITY: f32 = 700.0;
const MAX_FALL: f32 = 400.0;
/// `shakeTime` of a box that has lost its ground.
const SHAKE: f32 = 0.23;
/// Between the enemies and the shots of the hero.
const Z_BOX: f32 = -87.0;

/// `PockettedSpecialAmmoType` / `PickupType` dropped from ammo crates (`CrateBlock.cs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum SupplyDrop {
    #[default]
    Standard,
    TimeSlow,
    RemoteControlCar,
    Airstrike,
    MechDrop,
    AlienPheromones,
    Steroids,
    Flex(FlexPower),
}

impl SupplyDrop {
    /// Original `PickupType` integer used in `TERRITORIES[..].unlocked_pickup`.
    pub const fn pickup_id(self) -> u8 {
        match self {
            Self::Standard => 1,
            Self::RemoteControlCar => 2,
            Self::TimeSlow => 3,
            Self::Airstrike => 4,
            Self::MechDrop => 5,
            Self::AlienPheromones => 6,
            Self::Steroids => 7,
            Self::Flex(FlexPower::AirJump) => 10,
            Self::Flex(FlexPower::Invulnerability) => 11,
            Self::Flex(FlexPower::GoldenLight) => 12,
            Self::Flex(FlexPower::Teleport) => 13,
        }
    }

    /// `0..6` index into `L1TerrainSprites::crate_supply` and `SupplySprites::hud_icons`.
    pub const fn special_index(self) -> Option<usize> {
        match self {
            Self::Standard | Self::Flex(_) => None,
            Self::TimeSlow => Some(0),
            Self::RemoteControlCar => Some(1),
            Self::Airstrike => Some(2),
            Self::MechDrop => Some(3),
            Self::AlienPheromones => Some(4),
            Self::Steroids => Some(5),
        }
    }

    /// Encodes this drop as a `Rolled::variant` on a `raw == 18` wood crate.
    pub const fn crate_variant(self) -> usize {
        if let Self::Flex(power) = self {
            return FLEX_CRATE_BASE + power.hud_frame();
        }
        match self.special_index() {
            Some(idx) => SUPPLY_CRATE_BASE + idx,
            None => AMMO_CRATE,
        }
    }

    /// Decodes a `Rolled::variant` on a `raw == 18` wood crate back to its drop.
    pub const fn from_crate_variant(variant: usize) -> Option<Self> {
        if variant == AMMO_CRATE {
            return Some(Self::Standard);
        }
        if let Some(idx) = variant.checked_sub(FLEX_CRATE_BASE) {
            return match FlexPower::from_index(idx) {
                Some(power) => Some(Self::Flex(power)),
                None => None,
            };
        }
        match variant.checked_sub(SUPPLY_CRATE_BASE) {
            Some(0) => Some(Self::TimeSlow),
            Some(1) => Some(Self::RemoteControlCar),
            Some(2) => Some(Self::Airstrike),
            Some(3) => Some(Self::MechDrop),
            Some(4) => Some(Self::AlienPheromones),
            Some(5) => Some(Self::Steroids),
            _ => None,
        }
    }

    /// Maps explicit `DoodadType.AmmoCrate (59)` variation (`Map.cs:5705-5725`).
    pub const fn from_doodad_var(variation: i32) -> Option<Self> {
        match variation {
            0 => Some(Self::Standard),
            1 => Some(Self::TimeSlow),
            2 => Some(Self::RemoteControlCar),
            3 => Some(Self::Airstrike),
            4 => Some(Self::MechDrop),
            5 => Some(Self::AlienPheromones),
            6 => Some(Self::Steroids),
            _ => None,
        }
    }

    /// Parses `BF_SUPPLY` debug override (`timeslow|rccar|airstrike|mechdrop|pheromones|steroids|ammo`).
    pub fn from_env(spec: &str) -> Option<Self> {
        match spec.trim().to_ascii_lowercase().as_str() {
            "ammo" | "standard" => Some(Self::Standard),
            "timeslow" | "time" | "timecop" => Some(Self::TimeSlow),
            "rccar" | "car" | "racecar" => Some(Self::RemoteControlCar),
            "airstrike" => Some(Self::Airstrike),
            "mechdrop" | "mech" => Some(Self::MechDrop),
            "pheromones" | "alien" | "alienpheromones" => Some(Self::AlienPheromones),
            "steroids" | "vitamins" => Some(Self::Steroids),
            _ => None,
        }
    }
}

/// Shared sprites for pocketed supply drops (HUD icons, pheromone grenade, RC buggy,
/// airstrike bombardment rocket, and Muscle Temple golden prize).
#[derive(Resource, Clone, Default)]
pub struct SupplySprites {
    pub hud_icons: [Handle<Image>; 6],
    pub grenade_pheromones: Handle<Image>,
    pub rc_car: Handle<Image>,
    pub airstrike_rocket: Handle<Image>,
    pub flex_power_icon: Handle<Image>,
    pub golden_light: Handle<Image>,
    pub teleport_target: Handle<Image>,
}

impl SupplySprites {
    pub fn load(root: &Path, images: &mut Assets<Image>) -> Self {
        let mut load = |rel: &str| {
            let path = root.join(rel);
            match read_rgba_file(&path) {
                Ok((w, h, px)) => images.add(rgba_to_image(w, h, px, false)),
                Err(_) => images.add(rgba_to_image(2, 2, [255, 0, 255, 255].repeat(4), false)),
            }
        };
        Self {
            hud_icons: [
                load("biomes/interactive/hud_timeslow.rgba"),
                load("biomes/interactive/hud_rccar.rgba"),
                load("biomes/interactive/hud_airstrike.rgba"),
                load("biomes/interactive/hud_mechdrop.rgba"),
                load("biomes/interactive/hud_pheromones.rgba"),
                load("biomes/interactive/hud_steroids.rgba"),
            ],
            grenade_pheromones: load("biomes/interactive/grenade_pheromones.rgba"),
            rc_car: load("special/43.rgba"),
            airstrike_rocket: load("special/7.rgba"),
            flex_power_icon: load("biomes/interactive/flex_power_icon.rgba"),
            golden_light: load("biomes/interactive/golden_light.rgba"),
            teleport_target: load("biomes/interactive/teleport_target.rgba"),
        }
    }

    pub fn hud_icon(&self, drop: SupplyDrop) -> Option<Handle<Image>> {
        drop.special_index().map(|idx| self.hud_icons[idx].clone())
    }
}

#[derive(Clone, Default)]
pub struct AmmoSprites {
    ammo: Handle<Image>,
    special: [Handle<Image>; 6],
    golden_prize: Handle<Image>,
    full: Handle<Image>,
    taken: Handle<Image>,
}

impl AmmoSprites {
    pub fn load(mut load: impl FnMut(&str) -> Handle<Image>) -> Self {
        let mut load = |name: &str| load(&format!("biomes/interactive/{name}.rgba"));
        Self {
            ammo: load("ammo_box"),
            special: [
                load("ammo_box_timeslow"),
                load("ammo_box_rccar"),
                load("ammo_box_airstrike"),
                load("ammo_box_mechdrop"),
                load("ammo_box_pheromones"),
                load("ammo_box_steroids"),
            ],
            golden_prize: load("golden_prize"),
            full: load("ammo_full_bubble"),
            taken: load("ammo_bubble"),
        }
    }

    fn sheet(&self, drop: SupplyDrop) -> Handle<Image> {
        if matches!(drop, SupplyDrop::Flex(_)) {
            return self.golden_prize.clone();
        }
        match drop.special_index() {
            Some(idx) => self.special[idx].clone(),
            None => self.ammo.clone(),
        }
    }
}

/// It leaves the crate straight up, so it never moves sideways.
#[derive(Component)]
pub struct AmmoBox {
    pub drop: SupplyDrop,
    at: Vec2,
    motion: Motion,
    age: f32,
    /// "AMMO FULL".
    bubble: Entity,
}

enum Motion {
    /// With this speed upwards.
    Flies(f32),
    Rests,
    /// `shakeTime`.
    Shakes(f32),
}

impl AmmoBox {
    /// `RunMovement` and `Bounce`. The speed of a hard landing.
    fn step(&mut self, grid: &TerrainGrid, dt: f32) -> Option<f32> {
        let Vec2 { x, y } = self.at;
        // `Map.ConstrainToBlocks`: where a block stops it.
        let stop = |dy: f32| {
            let row = cell_of(y + dy + RADIUS.copysign(dy));
            (row != cell_of(y) && grid.is_solid(cell_of(x), row))
                .then(|| row as f32 * TILE - (TILE * 0.5 + RADIUS).copysign(dy))
        };
        match self.motion {
            Motion::Rests if stop(-1.0).is_some() => {}
            Motion::Rests => self.motion = Motion::Shakes(SHAKE),
            Motion::Shakes(left) => {
                let left = left - dt * (0.4 + left * 3.0);
                self.motion = if left > 0.0 {
                    Motion::Shakes(left)
                } else {
                    Motion::Flies(0.0)
                };
            }
            Motion::Flies(vel) => {
                let vel = (vel - GRAVITY * dt).max(-MAX_FALL);
                let stop = stop(vel * dt);
                self.at.y = stop.unwrap_or(y + vel * dt);
                let is_hard = stop.is_some() && vel.abs() > 30.0;
                self.motion = match stop {
                    Some(_) if is_hard => Motion::Flies(vel * -0.4),
                    Some(_) if vel <= 0.0 => Motion::Rests,
                    _ => Motion::Flies(vel),
                };
                return is_hard.then_some(vel.abs());
            }
        }
        None
    }

    fn sway(&self) -> f32 {
        match self.motion {
            Motion::Shakes(left) => (left * 120.0).sin(),
            _ => 0.0,
        }
    }
}

/// `CrateBlock.DestroyBlockInternal` and `Pickupable.Launch`.
fn launch(commands: &mut Commands, sheets: &AmmoSprites, at: Vec2, drop: SupplyDrop) {
    let z = Z_BOX + 0.9 * chance(at.x + at.y * 0.37);
    let over = Vec3::new(0.0, 17.0, Z_BUBBLE - z);
    let bubble = spawn_bubble(commands, sheets.full.clone(), &AMMO_FULL, over);
    let is_flex = matches!(drop, SupplyDrop::Flex(_));
    let cell = if is_flex { 8.0 } else { CELL };
    let draw = if is_flex { 12.0 } else { CELL };
    let sprite = Sprite {
        image: sheets.sheet(drop),
        rect: Some(frame_rect(0, 0, cell)),
        custom_size: Some(Vec2::splat(draw)),
        ..default()
    };
    let ammo = AmmoBox {
        drop,
        at,
        motion: Motion::Flies(LAUNCH),
        age: 0.0,
        bubble,
    };
    commands
        .spawn((ammo, sprite, Transform::from_translation(at.extend(z))))
        .add_child(bubble);
}

/// `ResetSpecialAmmo`. False if there is no need (`IsAmmoFull`).
fn refill(hero: &mut Player, bro: &BroDef, buffs: Option<&mut ActiveSpecialBuffs>) -> bool {
    if bro.id == brolander::ID {
        return buffs.is_some_and(|buffs| buffs.brolander.charge(hero));
    }
    let full = starting_ammo(bro);
    let is_needed = hero.special_ammo < full;
    if is_needed {
        hero.special_ammo = full;
    }
    is_needed
}

/// `Pickupable.Update` and `Collect`.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn run_ammo_boxes(
    mut commands: Commands,
    time: Res<Time>,
    mut grid: ResMut<TerrainGrid>,
    sprites: Option<Res<DoodadSprites>>,
    bro: Res<ActiveBroDef>,
    mut fb: PlayerFeedback,
    mut debug_spawned: Local<bool>,
    mut hero: Query<
        (
            &mut Player,
            &Transform,
            Option<&PlayerIntro>,
            Option<&PlayerLife>,
        ),
        Without<AmmoBox>,
    >,
    mut boxes: Query<(Entity, &mut AmmoBox, &mut Transform, &mut Sprite)>,
    mut bubbles: Query<&mut Bubble>,
) {
    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    let sheets = sprites.map(|s| s.ammo.clone()).unwrap_or_default();
    let mut hero = hero.single_mut().ok().filter(|(_, _, intro, life)| {
        !intro.is_some_and(|i| i.pending) && !life.is_some_and(|l| l.dead)
    });
    if !*debug_spawned && hero.is_some() {
        let mut did = false;
        if let Ok(spec) = std::env::var("BF_SUPPLY")
            && let Some(drop) = SupplyDrop::from_env(&spec)
            && let Some((_, hero_tf, ..)) = &hero
        {
            let at = feet_of(hero_tf, SPRITE_OFFSET_Y) + Vec2::new(24.0, 12.0);
            launch(&mut commands, &sheets, at, drop);
            did = true;
        }
        if let Ok(spec) = std::env::var("BF_FLEX")
            && let Some(power) = FlexPower::from_env(&spec)
            && let Some(b) = fb.buffs.as_deref_mut()
        {
            b.flex.power = Some(power);
            did = true;
        }
        if did {
            *debug_spawned = true;
        }
    }
    if !grid.spilled.is_empty() {
        for (at, drop) in std::mem::take(&mut grid.spilled) {
            launch(&mut commands, &sheets, at, drop);
            emit_sfx(&mut fb.sfx, Sfx::AmmoLaunch);
            emit_vfx(&mut fb.vfx, VfxEvent::PuffRing { pos: at });
        }
    }
    for (entity, mut ammo, mut tf, mut sprite) in &mut boxes {
        if let Some(speed) = ammo.step(&grid, dt) {
            emit_sfx(&mut fb.sfx, Sfx::AmmoBounce);
            if speed > 130.0 {
                let ground = ammo.at - Vec2::new(0.0, 4.0);
                let dust = puff_dust(DustKind::Land, ground, 0.0, 1.0, false);
                emit_vfx(&mut fb.vfx, dust);
            }
        }
        if ammo.at.y < -TILE {
            commands.entity(entity).try_despawn();
            continue;
        }
        (tf.translation.x, tf.translation.y) = (ammo.at.x + ammo.sway(), ammo.at.y);
        ammo.age += dt;
        if matches!(ammo.drop, SupplyDrop::Flex(_)) {
            let frame = (ammo.age / 0.04) as usize % 32;
            sprite.rect = Some(frame_rect(frame, 0, 8.0));
        } else {
            let frame = (ammo.age / FRAME_TIME) as usize % FRAMES;
            sprite.rect = Some(frame_rect(frame, 0, CELL));
        }

        let Some((player, hero_tf, ..)) = &mut hero else {
            continue;
        };
        let gap = (ammo.at - feet_of(hero_tf, SPRITE_OFFSET_Y)).abs();
        if ammo.age <= DELAY || gap.max_element() >= REACH {
            continue;
        }
        let collected = match ammo.drop {
            SupplyDrop::Standard => refill(player, &bro.0, fb.buffs.as_deref_mut()),
            SupplyDrop::Flex(power) => {
                if let Some(b) = fb.buffs.as_deref_mut() {
                    b.flex.power = Some(power);
                    if power == FlexPower::AirJump {
                        b.flex.air_jumps_left = 1;
                    }
                }
                true
            }
            pocketed => {
                if let Some(b) = fb.buffs.as_deref_mut() {
                    b.pocketed_specials.push(pocketed);
                }
                true
            }
        };
        if collected {
            if ammo.drop == SupplyDrop::Standard {
                let bottom = (ammo.at - Vec2::new(0.0, 15.0)).extend(Z_BUBBLE);
                spawn_bubble(&mut commands, sheets.taken.clone(), &RISING, bottom);
            }
            emit_sfx(&mut fb.sfx, Sfx::AmmoTaken);
            let pos = ammo.at + Vec2::new(0.0, 2.0);
            emit_vfx(&mut fb.vfx, VfxEvent::PuffDisappear { pos });
            commands.entity(entity).try_despawn();
        } else if let Ok(mut bubble) = bubbles.get_mut(ammo.bubble)
            && bubble.is_hidden()
        {
            bubble.show();
        }
    }
}

const BEACON_GRAVITY: f32 = 500.0;
const BEACON_HALF: Vec2 = Vec2::splat(3.5);
const MECH_DROP_FUSE: f32 = 0.85;
const PHEROMONE_LIFE: f32 = 2.0;
const PHEROMONE_DELAY: f32 = 0.3;
pub const PHEROMONE_X_RANGE: f32 = 128.0;
pub const PHEROMONE_Y_RANGE: f32 = 96.0;
pub const PHEROMONE_Y_OFFSET: f32 = 32.0;

/// Thrown `GrenadeAirstrike { callInMech: true }` flare that summons a dropped
/// empty American-painted pilotable `MookMech` from above the screen.
#[derive(Component, Debug, Clone)]
pub struct MechDropBeacon {
    pub vel: Vec2,
    pub life: f32,
    pub smoke_timer: f32,
}

/// Thrown `GrenaderAlienPheromones` sticky lure (`GrenaderAlienPheromones.cs`):
/// sticks to terrain, emits purple smoke plumes, and attracts aliens within
/// `128 × 96` px around `pos + (0, 32)`.
#[derive(Component, Debug, Clone)]
pub struct AlienPheromoneLure {
    pub vel: Vec2,
    pub life: f32,
    pub delay: f32,
    pub stuck: bool,
    pub smoke_timer: f32,
}

impl AlienPheromoneLure {
    pub fn is_active(&self) -> bool {
        self.delay <= 0.0 && self.life > 0.0
    }
}

pub fn spawn_mech_drop_beacon(
    commands: &mut Commands,
    image: Handle<Image>,
    ducking: bool,
    grounded: bool,
    pos: Vec2,
    dir: f32,
) {
    let (gx, gy, vx, vy) = if ducking && grounded {
        (pos.x + dir * 6.0, pos.y + 3.0, dir * 30.0, 70.0)
    } else {
        (pos.x + dir * 8.0, pos.y + 8.0, dir * 200.0, 150.0)
    };
    commands.spawn((
        MechDropBeacon {
            vel: Vec2::new(vx, vy),
            life: MECH_DROP_FUSE,
            smoke_timer: 0.0,
        },
        Sprite {
            image,
            custom_size: Some(Vec2::splat(16.0)),
            color: Color::srgb(0.45, 0.78, 1.0),
            ..default()
        },
        Transform::from_xyz(gx, gy, crate::player::Z_BULLET - 0.2),
    ));
}

pub fn spawn_pheromone_lure(
    commands: &mut Commands,
    image: Handle<Image>,
    ducking: bool,
    grounded: bool,
    pos: Vec2,
    dir: f32,
) {
    let (gx, gy, vx, vy) = if ducking && grounded {
        (pos.x + dir * 6.0, pos.y + 3.0, dir * 30.0, 70.0)
    } else {
        (pos.x + dir * 8.0, pos.y + 8.0, dir * 200.0, 150.0)
    };
    commands.spawn((
        AlienPheromoneLure {
            vel: Vec2::new(vx, vy),
            life: PHEROMONE_LIFE,
            delay: PHEROMONE_DELAY,
            stuck: false,
            smoke_timer: 0.0,
        },
        Sprite {
            image,
            custom_size: Some(Vec2::splat(16.0)),
            ..default()
        },
        Transform::from_xyz(gx, gy, crate::player::Z_BULLET - 0.2),
    ));
}

/// Steps active [`MechDropBeacon`] flares and [`AlienPheromoneLure`] sticky grenades.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_supply_beacons(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    interactive: Option<Res<crate::bosses::InteractiveSprites>>,
    cameras: Query<&Transform, With<crate::parallax::ParallaxCamera>>,
    mut fb: PlayerFeedback,
    mut beacons: Query<
        (Entity, &mut MechDropBeacon, &mut Transform),
        (
            Without<AlienPheromoneLure>,
            Without<crate::parallax::ParallaxCamera>,
        ),
    >,
    mut lures: Query<
        (Entity, &mut AlienPheromoneLure, &mut Transform),
        (
            Without<MechDropBeacon>,
            Without<crate::parallax::ParallaxCamera>,
        ),
    >,
) {
    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    let cam_top = cameras.single().map_or(240.0, |c| {
        c.translation.y + crate::parallax::VIEW_HALF_WIDTH * 9.0 / 16.0
    });

    for (entity, mut beacon, mut tf) in &mut beacons {
        let prev = tf.translation.truncate();
        beacon.vel.y -= BEACON_GRAVITY * dt;
        let mut next = prev + beacon.vel * dt;
        if crate::terrain::collides_solid_centered(&grid, Vec2::new(next.x, prev.y), BEACON_HALF) {
            beacon.vel.x *= -0.6;
            beacon.vel.y *= 0.8;
            next.x = prev.x;
        }
        if crate::terrain::collides_solid_centered(&grid, Vec2::new(next.x, next.y), BEACON_HALF) {
            if beacon.vel.y < 0.0 {
                beacon.vel.x *= 0.48;
            }
            beacon.vel.y *= -0.4;
            next.y = prev.y;
        }
        tf.translation.x = next.x;
        tf.translation.y = next.y;
        tf.rotate_z(-beacon.vel.x.signum() * 5.0 * dt);
        beacon.smoke_timer += dt;
        if beacon.smoke_timer >= 0.06 {
            beacon.smoke_timer -= 0.06;
            emit_vfx(
                &mut fb.vfx,
                VfxEvent::PuffDisappear {
                    pos: next + Vec2::Y * 4.0,
                },
            );
        }
        beacon.life -= dt;
        if beacon.life <= 0.0 {
            crate::bosses::spawn_dropped_mech(
                &mut commands,
                interactive.as_deref(),
                next.x,
                cam_top + 200.0,
            );
            emit_sfx(&mut fb.sfx, Sfx::Explosion);
            emit_vfx(&mut fb.vfx, VfxEvent::PuffRing { pos: next });
            commands.entity(entity).try_despawn();
        }
    }

    for (entity, mut lure, mut tf) in &mut lures {
        let prev = tf.translation.truncate();
        if lure.stuck {
            if !crate::terrain::collides_solid_centered(&grid, prev, BEACON_HALF * 2.0) {
                lure.stuck = false;
            }
        } else {
            lure.vel.y -= BEACON_GRAVITY * dt;
            let next = prev + lure.vel * dt;
            if crate::terrain::collides_solid_centered(&grid, next, BEACON_HALF) {
                lure.stuck = true;
                lure.vel = Vec2::ZERO;
            } else {
                tf.translation.x = next.x;
                tf.translation.y = next.y;
                tf.rotate_z(-lure.vel.x.signum() * 8.0 * dt);
            }
        }
        if lure.delay > 0.0 {
            lure.delay = (lure.delay - dt).max(0.0);
        }
        let rate = if lure.stuck { 0.034 } else { 0.1 };
        lure.smoke_timer += dt;
        if lure.smoke_timer >= rate {
            lure.smoke_timer -= rate;
            emit_vfx(
                &mut fb.vfx,
                VfxEvent::PuffDisappear {
                    pos: tf.translation.truncate() + Vec2::Y * 4.0,
                },
            );
        }
        lure.life -= dt;
        if lure.life <= 0.0 {
            emit_vfx(
                &mut fb.vfx,
                VfxEvent::PuffRing {
                    pos: tf.translation.truncate(),
                },
            );
            commands.entity(entity).try_despawn();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::{CAMPAIGN_MISSIONS, Doodad, LevelData, LevelMeta, Territory};
    use crate::save::{CampaignProgress, GameMode};
    use crate::terrain::unlocked_supply_pool;
    use std::time::Duration;

    fn test_player(special_ammo: u8, spawn: Vec2) -> Player {
        Player {
            spawn,
            vel: Vec2::ZERO,
            facing: 1.0,
            grounded: true,
            ducking: false,
            on_ladder: false,
            wall_dir: 0,
            action: crate::player::Action::Idle,
            frame: 0,
            frame_counter: 0.0,
            frame_rate: 0.1,
            coyote: 0.0,
            jump_buffer: 0.0,
            jump_hold: 0.0,
            fire_counter: 0.0,
            was_fire: false,
            gun_frame: 0,
            gun_counter: 0.0,
            knife_hand: 0,
            last_knife_stab_y: 0.0,
            special_ammo,
            using_special: false,
            special_thrown: false,
        }
    }

    fn liberate(progress: &mut CampaignProgress, territories: &[Territory]) {
        for (idx, m) in CAMPAIGN_MISSIONS.iter().enumerate() {
            if territories.contains(&m.territory) {
                progress.mark_completed(idx);
            }
        }
    }

    fn wood_level(theme: u8, roof_rows: usize) -> LevelData {
        let w = 20;
        let h = 16;
        let mut raw_terrain = vec![vec![0u8; w]; h];
        // Floor of wood crates (raw 18) across row 1 and row 2 -> 40 crates (>= 23).
        raw_terrain[1].fill(18);
        raw_terrain[2].fill(18);
        // Optional thick roof at top of level.
        for row in raw_terrain.iter_mut().skip(h - roof_rows) {
            for cell in row.iter_mut() {
                *cell = 1;
            }
        }
        LevelData {
            width: w,
            height: h,
            spawn_tile: (2, 3),
            fg_lines: Vec::new(),
            bg_lines: Vec::new(),
            raw_terrain,
            raw_back: vec![vec![0u8; w]; h],
            doodads: Vec::new(),
            triggers: Vec::new(),
            meta: LevelMeta {
                theme,
                ammo_crates: true,
                ..LevelMeta::default()
            },
            first_col: 0,
            start: None,
        }
    }

    #[test]
    fn campaign_supply_pool_gates_ammo_and_covert_unlocks_faithfully() {
        let jungle = wood_level(0, 0);
        let alien = wood_level(5, 0);
        let mut progress = CampaignProgress::default();

        // Normal campaign BEFORE liberating Covert: Ammo -> empty pool, zero random crates!
        assert!(unlocked_supply_pool(&jungle, &progress, GameMode::Normal, true).is_empty());
        let mut grid_locked = TerrainGrid::from_level(&jungle);
        grid_locked.hide_ammo_with_pool(
            &jungle,
            0,
            &unlocked_supply_pool(&jungle, &progress, GameMode::Normal, true),
        );
        assert!(
            grid_locked.rolled.is_empty(),
            "no random ammo crates before Covert: Ammo is liberated"
        );

        // Liberate Covert: Ammo -> unlocks Standard ammo crates!
        liberate(&mut progress, &[Territory::CovertAmmo]);
        let pool = unlocked_supply_pool(&jungle, &progress, GameMode::Normal, true);
        assert_eq!(pool, vec![SupplyDrop::Standard]);
        let mut grid_unlocked = TerrainGrid::from_level(&jungle);
        grid_unlocked.hide_ammo_with_pool(&jungle, 0, &pool);
        assert!(
            grid_unlocked
                .rolled
                .values()
                .any(|r| r.variant == SupplyDrop::Standard.crate_variant()),
            "random ammo crates appear once Covert: Ammo is liberated"
        );

        // Liberate all remaining Covert Missions -> all 5 pocketed drops unlock!
        liberate(
            &mut progress,
            &[
                Territory::CovertDash,
                Territory::CovertMacBrover,
                Territory::CovertMech,
                Territory::CovertTimeBro,
                Territory::CovertAlien,
            ],
        );
        let jungle_pool = unlocked_supply_pool(&jungle, &progress, GameMode::Normal, true);
        assert!(jungle_pool.contains(&SupplyDrop::Standard));
        assert!(jungle_pool.contains(&SupplyDrop::RemoteControlCar));
        assert!(jungle_pool.contains(&SupplyDrop::MechDrop));
        assert!(jungle_pool.contains(&SupplyDrop::Steroids));
        assert!(jungle_pool.contains(&SupplyDrop::TimeSlow));
        assert!(
            !jungle_pool.contains(&SupplyDrop::AlienPheromones),
            "AlienPheromones only enters pool on levels with aliens"
        );

        let alien_pool = unlocked_supply_pool(&alien, &progress, GameMode::Normal, true);
        assert_eq!(
            alien_pool
                .iter()
                .filter(|&&d| d == SupplyDrop::AlienPheromones)
                .count(),
            2,
            "AlienPheromones gets 2x weight on alien levels (CrateBlock.cs:200)"
        );

        // Ironbro mode immediately grants Standard, Airstrike, RemoteControlCar.
        let fresh = CampaignProgress::default();
        let iron_pool = unlocked_supply_pool(&jungle, &fresh, GameMode::Ironbro, true);
        assert!(iron_pool.contains(&SupplyDrop::Standard));
        assert!(iron_pool.contains(&SupplyDrop::Airstrike));
        assert!(iron_pool.contains(&SupplyDrop::RemoteControlCar));
    }

    #[test]
    fn enclosed_roof_filters_out_mechdrop_and_airstrike_and_explicit_doodads_keep_type() {
        let mut roofed = wood_level(0, 6);
        roofed.doodads.push(Doodad {
            dtype: 59,
            variation: 4, // crateMechDrop
            x: 5,
            y: 4,
        });
        roofed.doodads.push(Doodad {
            dtype: 59,
            variation: 6, // crateSteroids
            x: 6,
            y: 4,
        });
        let mut grid = TerrainGrid::from_level(&roofed);
        assert!(!grid.is_map_open_above_crate(2, 1));
        grid.hide_ammo_with_pool(&roofed, 0, &[SupplyDrop::MechDrop, SupplyDrop::Airstrike]);
        // No random crate on rows 1..=2 should get MechDrop or Airstrike under the 6-row roof.
        for (&(_, y), r) in &grid.rolled {
            if y <= 2 {
                panic!("roofed random crate unexpectedly got variant {}", r.variant);
            }
        }
        // Explicit AmmoCrate(4) and AmmoCrate(6) doodads spill their exact SupplyDrop!
        grid.collapse_cell(5, 4);
        grid.collapse_cell(6, 4);
        let drops: Vec<SupplyDrop> = grid.spilled.iter().map(|&(_, d)| d).collect();
        assert_eq!(drops, vec![SupplyDrop::MechDrop, SupplyDrop::Steroids]);
    }

    #[test]
    fn pocketed_supply_drops_activate_all_effects_and_refill_special_ammo() {
        use crate::assets::bro_defs;
        use crate::bosses::{MechState, MookMech};
        use crate::input::PlayerInput;
        use crate::player::{
            Player, PlayerLife, RemoteControlCar, TimeSlow, bros::brodell::AirstrikeBeacon,
            update_player,
        };

        let make_app = |drop: SupplyDrop| {
            let mut app = App::new();
            app.add_plugins(MinimalPlugins);
            app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                Duration::from_secs_f32(1.0 / 60.0),
            ));
            app.init_resource::<Assets<Image>>();
            let level = wood_level(0, 0);
            let grid = TerrainGrid::from_level(&level);
            app.insert_resource(grid);
            app.insert_resource(ActiveBroDef(bro_defs::BROS[0])); // Rambro
            app.insert_resource(crate::assets::PlayerSprites {
                body: Handle::default(),
                gun: Handle::default(),
                alt_body: None,
                alt_gun: None,
                extra: Vec::new(),
                projectile: None,
                special: None,
                alt_special: None,
                indicator: Handle::default(),
                grenade: Handle::default(),
            });
            app.insert_resource(SupplySprites::default());
            app.insert_resource(TimeSlow::default());
            let mut buffs = ActiveSpecialBuffs::default();
            buffs.pocketed_specials.push(drop);
            app.insert_resource(buffs);
            app.insert_resource(PlayerInput::default());
            app.add_message::<Sfx>();
            app.add_message::<VfxEvent>();
            app.add_message::<crate::player::Explosion>();
            app.add_message::<crate::player::PanicPulse>();
            app.add_message::<crate::player::MissileHit>();
            app.add_message::<crate::footsteps::Tread>();
            app.add_message::<crate::hearing::Whisper>();
            app.world_mut().spawn((
                test_player(0, Vec2::new(80.0, 48.0)),
                PlayerLife::default(),
                Sprite::default(),
                Transform::from_xyz(80.0, 48.0 + SPRITE_OFFSET_Y, 0.0),
            ));
            app.add_systems(Update, (update_player, update_supply_beacons).chain());
            app
        };

        let trigger_special = |app: &mut App| {
            // Prime frame 1 so `*last_bro_id` initializes before Special is pressed.
            app.update();
            app.world_mut()
                .resource_mut::<PlayerInput>()
                .special_just_pressed = true;
            for i in 0..16 {
                if i > 0 {
                    app.world_mut()
                        .resource_mut::<PlayerInput>()
                        .special_just_pressed = false;
                }
                app.update();
            }
        };

        // 1. TimeSlow
        let mut app = make_app(SupplyDrop::TimeSlow);
        trigger_special(&mut app);
        assert!(app.world().resource::<TimeSlow>().timer > 0.8);
        assert!(
            app.world()
                .resource::<ActiveSpecialBuffs>()
                .time_bro
                .boost_time
                > 1.0
        );
        assert!(
            app.world()
                .resource::<ActiveSpecialBuffs>()
                .pocketed_specials
                .is_empty()
        );
        assert_eq!(
            app.world_mut()
                .query::<&Player>()
                .single(app.world())
                .unwrap()
                .special_ammo,
            starting_ammo(&bro_defs::BROS[0])
        );

        // 2. Steroids / Vitamins
        let mut app = make_app(SupplyDrop::Steroids);
        trigger_special(&mut app);
        let buffs = app.world().resource::<ActiveSpecialBuffs>();
        assert!(buffs.steroids_timer > 9.0);
        let (sx, sy) = crate::player::bros::stat_scale(0, buffs);
        assert!((sx - 1.2).abs() < 0.01 && (sy - 1.1).abs() < 0.01);

        // 3. RemoteControlCar (usable by Rambro!)
        let mut app = make_app(SupplyDrop::RemoteControlCar);
        trigger_special(&mut app);
        assert_eq!(
            app.world_mut()
                .query::<&RemoteControlCar>()
                .iter(app.world())
                .count(),
            1
        );
        assert!(
            app.world()
                .resource::<ActiveSpecialBuffs>()
                .bronnar_jensen
                .car
                .is_some()
        );

        // 4. MechDrop -> beacon spawns, pops after fuse, drops empty MookMech!
        let mut app = make_app(SupplyDrop::MechDrop);
        trigger_special(&mut app);
        assert_eq!(
            app.world_mut()
                .query::<&MechDropBeacon>()
                .iter(app.world())
                .count(),
            1
        );
        for _ in 0..80 {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(Duration::from_secs_f32(1.0 / 60.0));
            app.update();
        }
        let mechs: Vec<&MookMech> = app
            .world_mut()
            .query::<&MookMech>()
            .iter(app.world())
            .collect();
        assert_eq!(mechs.len(), 1);
        assert_eq!(mechs[0].state, MechState::Empty);

        // 5. AlienPheromones -> sticky lure activates!
        let mut app = make_app(SupplyDrop::AlienPheromones);
        trigger_special(&mut app);
        assert_eq!(
            app.world_mut()
                .query::<&AlienPheromoneLure>()
                .iter(app.world())
                .count(),
            1
        );
        for _ in 0..25 {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(Duration::from_secs_f32(1.0 / 60.0));
            app.update();
        }
        assert!(
            app.world_mut()
                .query::<&AlienPheromoneLure>()
                .single(app.world())
                .unwrap()
                .is_active()
        );

        // 6. Airstrike -> spawns AirstrikeBeacon for Rambro!
        let mut app = make_app(SupplyDrop::Airstrike);
        trigger_special(&mut app);
        assert_eq!(
            app.world_mut()
                .query::<&AirstrikeBeacon>()
                .iter(app.world())
                .count(),
            1
        );
    }

    #[test]
    fn hud_pips_show_single_pocketed_supply_icon_then_restore_native_grenades() {
        use crate::hud::{HudGrenadePip, update_hud_pips};

        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        let mut images = Assets::<Image>::default();
        let native_icon = images.add(rgba_to_image(1, 1, vec![255, 0, 0, 255], false));
        let mech_icon = images.add(rgba_to_image(1, 1, vec![0, 0, 255, 255], false));
        app.insert_resource(crate::assets::HudSprites {
            avatar: Handle::default(),
            fire_avatar_1: Handle::default(),
            fire_avatar_2: Handle::default(),
            dead_avatar: Handle::default(),
            alt_avatar: None,
            grenade: native_icon.clone(),
            rescue_circle: Handle::default(),
            rescue_plus1: Handle::default(),
            lives: Vec::new(),
            white: Handle::default(),
        });
        let mut supply = SupplySprites::default();
        supply.hud_icons[SupplyDrop::MechDrop.special_index().unwrap()] = mech_icon.clone();
        app.insert_resource(supply);
        let mut buffs = ActiveSpecialBuffs::default();
        buffs.pocketed_specials.push(SupplyDrop::MechDrop);
        app.insert_resource(buffs);
        app.world_mut().spawn(test_player(3, Vec2::ZERO));
        for i in 0..6 {
            app.world_mut().spawn((
                HudGrenadePip(i),
                Visibility::Inherited,
                Sprite {
                    image: native_icon.clone(),
                    ..default()
                },
            ));
        }
        app.add_systems(Update, update_hud_pips);
        app.update();

        // While MechDrop is pocketed: pip 0 shows mech_icon, pips 1..6 hidden.
        for (pip, vis, sprite) in app
            .world_mut()
            .query::<(&HudGrenadePip, &Visibility, &Sprite)>()
            .iter(app.world())
        {
            if pip.0 == 0 {
                assert_eq!(*vis, Visibility::Inherited);
                assert_eq!(sprite.image, mech_icon);
            } else {
                assert_eq!(*vis, Visibility::Hidden);
            }
        }

        // After using pocketed special: restores native icon and 3 pips!
        app.world_mut()
            .resource_mut::<ActiveSpecialBuffs>()
            .pocketed_specials
            .clear();
        app.update();
        for (pip, vis, sprite) in app
            .world_mut()
            .query::<(&HudGrenadePip, &Visibility, &Sprite)>()
            .iter(app.world())
        {
            assert_eq!(sprite.image, native_icon);
            let want = if pip.0 < 3 {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
            assert_eq!(*vis, want);
        }
    }
}
