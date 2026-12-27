//! The caged bros: bars that break and fall, the bubble, the canopy, and the rescue.

use bevy::prelude::*;

use super::mook_spawn::canopy_sprite;
use super::mooks::{MOOK_GRAVITY, MOOK_HALF, MOOK_MAX_FALL, Mook, MookExtra, crush};
use super::pure_evil::{PureEvil, SatanAi};
use super::{DoodadSprites, feet_of};
use crate::assets::{HudSprites, L1TerrainSprites};
use crate::audio::{Sfx, emit_sfx};
use crate::beheading::Victim;
use crate::blows::{Blows, Shell};
use crate::cutscene::{CutsceneQueue, CutsceneState, SeenIntros};
use crate::decor::layer;
use crate::hud::HudLivesText;
use crate::level::Doodad;
use crate::parallax::TILE;
use crate::player::{
    ActiveBroDef, BroUnlocks, PendingBroSwitch, Player, PlayerIntro, PlayerLife, PlayerLives,
    SPRITE_OFFSET_Y, Z_PLAYER, next_bro_def,
};
use crate::terrain::{TerrainGrid, move_and_collide, standing_on_solid};
use crate::vfx::{VfxEvent, emit_vfx};
use crate::villagers::Z_BUBBLE;

/// The bars are before the units.
const Z_CAGE: f32 = layer(-10.0);

// Cage bars bounds (32x32) with a little margin for Hobro at the bottom.
pub(super) const CAGE_HALF: Vec2 = Vec2::new(16.0, 17.0);
const SAVEME_FRAMES: usize = 23;
const SAVEME_FRAME_W: f32 = 32.0;
const SAVEME_FRAME_H: f32 = 32.0;
const SAVEME_INTERVAL: f32 = 1.5;
const SAVEME_POP_TIME: f32 = 0.6;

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

pub(super) fn spawn_level_cage(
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

pub(super) fn break_cage(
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
