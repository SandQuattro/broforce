use bevy::prelude::*;

use crate::assets::bro_defs::BroDef;
use crate::audio::{Sfx, emit_sfx};
use crate::coop::{CoopArt, PlayerSlot};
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
use crate::terrain::TerrainGrid;
use crate::vfx::{DustKind, VfxEvent, emit_vfx, puff_dust};
use crate::villagers::{AMMO_FULL, Bubble, RISING, Z_BUBBLE, spawn_bubble};

use super::{AmmoSprites, SupplyDrop};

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
    #[cfg(test)]
    pub fn test_stub(drop: SupplyDrop, at: Vec2) -> Self {
        Self {
            drop,
            at,
            motion: Motion::Rests,
            age: 0.0,
            bubble: Entity::PLACEHOLDER,
        }
    }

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
    coop_art: Option<Res<CoopArt>>,
    mut fb: PlayerFeedback,
    mut debug_spawned: Local<bool>,
    mut hero: Query<
        (
            Option<&PlayerSlot>,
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
    if !*debug_spawned
        && let Some((_, _, hero_tf, ..)) = hero.iter().find(|(_, _, _, intro, life)| {
            !intro.is_some_and(|i| i.pending) && !life.is_some_and(|l| l.dead)
        })
    {
        let mut did = false;
        if let Ok(spec) = std::env::var("BF_SUPPLY")
            && let Some(drop) = SupplyDrop::from_env(&spec)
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

        if ammo.age <= DELAY {
            continue;
        }
        let Some((slot_opt, mut player, ..)) =
            hero.iter_mut().find(|(_, _, hero_tf, intro, life)| {
                !intro.is_some_and(|i| i.pending)
                    && !life.is_some_and(|l| l.dead)
                    && (ammo.at - feet_of(hero_tf, SPRITE_OFFSET_Y))
                        .abs()
                        .max_element()
                        < REACH
            })
        else {
            continue;
        };
        let slot = slot_opt.copied().unwrap_or(PlayerSlot::P1).0;
        let slot_bro = if slot == 0 {
            bro.0
        } else {
            coop_art
                .as_deref()
                .and_then(|a| a.def(slot))
                .unwrap_or(bro.0)
        };
        let slot_buffs = fb.buffs_for_mut(slot);
        let collected = match ammo.drop {
            SupplyDrop::Standard => refill(&mut player, &slot_bro, slot_buffs),
            SupplyDrop::Flex(power) => {
                if let Some(b) = slot_buffs {
                    b.flex.power = Some(power);
                    if power == FlexPower::AirJump {
                        b.flex.air_jumps_left = 1;
                    }
                }
                true
            }
            pocketed => {
                if let Some(b) = slot_buffs {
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
