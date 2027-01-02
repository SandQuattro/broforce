//! Shared strike and update systems for [`AlienMosquitoHive`] and [`AlienMouthDoor`].

use bevy::prelude::*;

use crate::blows::Blows;
use crate::bosses::InteractiveSprites;
use crate::doodads::{DoodadSprites, feet_of};
use crate::parallax::ParallaxCamera;
use crate::player::{Player, PlayerFeedback, PlayerIntro, PlayerLife, SPRITE_OFFSET_Y};
use crate::terrain::TerrainGrid;
use crate::triggers::view_half;

use super::hive::{AlienMosquitoHive, update_mosquito_hives};
use super::mouth_door::{AlienMouthDoor, DoorHitTarget, update_mouth_doors};

/// Applies bullets, melee `StrikeBox`es, and explosions (`Blows`) to all
/// `AlienMosquitoHive`s and `AlienMouthDoor`s in a single `blows.at` pass so
/// explosions hit every turret/door in range.
pub fn strike_alien_turrets(
    mut blows: Blows,
    mut hives: Query<&mut AlienMosquitoHive>,
    mut doors: Query<&mut AlienMouthDoor>,
) {
    enum TurretTarget {
        HiveBody(usize),
        HiveRubble(usize, usize),
        Door(usize, DoorHitTarget),
    }

    let mut hive_list: Vec<_> = hives.iter_mut().collect();
    let mut door_list: Vec<_> = doors.iter_mut().collect();
    let mut targets = Vec::new();
    let mut shells = Vec::new();

    for (hi, hive) in hive_list.iter().enumerate() {
        if !hive.destroyed {
            targets.push(TurretTarget::HiveBody(hi));
            shells.push(hive.hive_shell());
            targets.push(TurretTarget::HiveBody(hi));
            shells.push(hive.extra_shell());
        } else {
            for (ri, sh) in hive.rubble_shells() {
                targets.push(TurretTarget::HiveRubble(hi, ri));
                shells.push(sh);
            }
        }
    }

    for (di, door) in door_list.iter().enumerate() {
        for (dt, sh) in door.active_shells() {
            targets.push(TurretTarget::Door(di, dt));
            shells.push(sh);
        }
    }

    if shells.is_empty() {
        return;
    }

    for (idx, dmg) in blows.at(&shells) {
        match targets[idx] {
            TurretTarget::HiveBody(hi) => hive_list[hi].apply_body_hit(dmg),
            TurretTarget::HiveRubble(hi, ri) => hive_list[hi].apply_rubble_hit(ri, dmg),
            TurretTarget::Door(di, dt) => door_list[di].apply_hit(dt, dmg),
        }
    }
}

/// Updates all `AlienMosquitoHive` (`var = 1, 4`) and `AlienMouthDoor` (`var = 2, 3`) turrets.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_alien_turrets(
    mut commands: Commands,
    time: Res<Time>,
    mut grid: ResMut<TerrainGrid>,
    sprites: Option<Res<InteractiveSprites>>,
    doodad_sprites: Option<Res<DoodadSprites>>,
    mut fb: PlayerFeedback,
    cameras: Query<&Transform, (With<ParallaxCamera>, Without<Player>)>,
    mut hero_q: Query<
        (&Transform, Option<&PlayerIntro>, Option<&mut PlayerLife>),
        (With<Player>, Without<ParallaxCamera>),
    >,
    mut hives: Query<&mut AlienMosquitoHive>,
    mut doors: Query<&mut AlienMouthDoor>,
    mut visuals: Query<(&mut Transform, &mut Sprite), (Without<Player>, Without<ParallaxCamera>)>,
) {
    if fb.cutscene.as_deref().is_some_and(|c| c.active)
        || fb.fail.as_deref().is_some_and(|f| f.active)
    {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    let view = cameras.single().ok();
    let is_visible = |at: Vec2, margin: Vec2| {
        view.is_none_or(|cam| {
            let away = (at - cam.translation.truncate()).abs();
            away.cmple(view_half(cam) + margin).all()
        })
    };
    let mut lives: Vec<(Vec2, Option<Mut<PlayerLife>>)> = hero_q
        .iter_mut()
        .filter(|(_, intro, life)| {
            !intro.is_some_and(|i| i.pending) && !life.as_ref().is_some_and(|l| l.dead)
        })
        .map(|(tf, _, life)| (feet_of(tf, SPRITE_OFFSET_Y), life))
        .collect();
    let heroes: Vec<Vec2> = lives.iter().map(|(feet, _)| *feet).collect();

    update_mosquito_hives(
        &mut commands,
        dt,
        &mut grid,
        sprites.as_deref(),
        doodad_sprites.as_deref(),
        &mut fb,
        &heroes,
        &is_visible,
        &mut hives,
        &mut visuals,
    );

    update_mouth_doors(
        &mut commands,
        dt,
        &mut grid,
        sprites.as_deref(),
        &mut fb,
        &mut lives,
        &heroes,
        &is_visible,
        &mut doors,
        &mut visuals,
    );
}
