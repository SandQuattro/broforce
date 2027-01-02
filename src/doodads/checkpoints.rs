//! Checkpoints, and the flags that they raise.

use bevy::prelude::*;

use super::pure_evil::PureEvil;
use super::{Z_DOODAD, feet_of};
use crate::assets::L1TerrainSprites;
use crate::assets::decor_prefabs::TOWER_FLAG;
use crate::audio::{Sfx, Voices, emit_sfx, emit_voice};
use crate::brotality::Brotality;
use crate::coop::{PlayerSlot, slot_of};
use crate::cutscene::CutsceneState;
use crate::decor::layer;
use crate::exit_portal::spawn_exit_portal;
use crate::extraction::ExtractionState;
use crate::level::RestartPoint;
use crate::parallax::TILE;
use crate::player::parachute::Parachute;
use crate::player::{Player, PlayerIntro, PlayerLife, PlayerLives, SPRITE_OFFSET_Y};
use crate::terrain::TerrainGrid;
use crate::vehicles::drill_carrier::ground_below;

const FLAG_FRAME_W: f32 = 26.0;
const FLAG_FRAME_H: f32 = 32.0;
const FLAG_FRAMES: usize = 33;
const FLAG_RAISE_SPEED: f32 = 130.0;
const FLAG_FRAME_TIME: f32 = 0.027;
const FLAG_RAISE: f32 = 32.0;
/// The centre of the raised flag of an ordinary checkpoint.
const FLAG_AT: [f32; 2] = [13.0, 26.0];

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

/// The pole of a tower is one of its parts (`raise_towers`).
pub(super) fn spawn_checkpoint(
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
pub(super) fn spawn_air_drop(commands: &mut Commands, variation: i32, pos: Vec2) {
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
    grid: Option<Res<TerrainGrid>>,
    cutscene: Option<Res<CutsceneState>>,
    fail: Option<Res<crate::flow::MissionFail>>,
    mut extraction: Option<ResMut<ExtractionState>>,
    mut restart: Option<ResMut<RestartPoint>>,
    mut lives: Option<ResMut<PlayerLives>>,
    mut brotality: Option<ResMut<Brotality>>,
    stats: Option<Res<crate::menu::MissionStats>>,
    (mut sfx, mut voices): (Option<ResMut<Messages<Sfx>>>, Option<ResMut<Voices>>),
    mut player_q: Query<
        (
            Option<&PlayerSlot>,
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
    let players: Vec<(PlayerSlot, Vec2, Option<Vec2>, f32)> = player_q
        .iter()
        .filter(|(_, _, _, intro, life, _)| {
            !intro.is_some_and(|i| i.pending)
                && life.is_none_or(|life| !life.dead || life.hit_applied)
        })
        .map(|(slot, player, player_tf, ..)| {
            let feet = feet_of(player_tf, SPRITE_OFFSET_Y);
            let ground = grid
                .as_deref()
                .and_then(|grid| ground_below(grid, feet, 196.0))
                .filter(|ground| feet.y > ground + 48.0);
            let shadow = ground.map(|ground| Vec2::new(feet.x, ground + 32.0));
            (slot_of(slot), feet, shadow, player.vel.x)
        })
        .collect();
    for mut cp in &mut checkpoint_q {
        // `CheckPoint.IsBlockedByUnit`: by the Satan next to it.
        let is_held = cp.is_final
            && evils
                .iter()
                .any(|(e, tf)| e.alive && tf.translation.truncate().distance(cp.cell) < 96.0);
        let first = (players.iter()).find(|&&(_, feet, shadow, vx)| {
            let is_near = |at: Vec2| is_at_checkpoint(cp.cell, at, vx);
            is_near(feet) || shadow.is_some_and(is_near)
        });
        let Some(&(hero, ..)) = first.filter(|_| !is_held) else {
            continue;
        };
        // `SetCheckPoint` and `GetCheckPointOffset`, for one that any hero has reached
        // before as well (updates spawn point for the whole squad).
        for (_, mut player, _, _, _, mut chute) in &mut player_q {
            player.spawn = cp.cell + Vec2::new(8.0, 16.0);
            chute.drop = cp.drop;
        }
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
            emit_voice(&mut sfx, &mut voices, hero, Sfx::Cheer);
        }
        if cp.is_final && grid.as_deref().is_some_and(|grid| grid.is_hell) {
            spawn_exit_portal(&mut commands, cp.cell);
        } else if cp.is_final
            && let Some(ext) = extraction.as_deref_mut()
        {
            ext.call(cp.cell);
        }
    }
}

pub fn update_checkpoint_flags(
    time: Res<Time>,
    mut checkpoint_q: Query<&mut Checkpoint>,
    mut flag_q: Query<
        (&mut Transform, &mut Sprite, &mut Visibility),
        (With<CheckpointFlag>, Without<Checkpoint>),
    >,
) {
    let dt = time.delta_secs().clamp(0.0, 0.05);
    for mut cp in &mut checkpoint_q {
        let Ok((mut tf, mut sprite, mut vis)) = flag_q.get_mut(cp.flag) else {
            continue;
        };
        if !cp.activated {
            *vis = Visibility::Hidden;
            continue;
        }
        cp.rise = (cp.rise + FLAG_RAISE_SPEED * dt).min(FLAG_RAISE);
        cp.anim_time += dt;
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
