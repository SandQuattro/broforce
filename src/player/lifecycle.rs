//! Hero spawning (`spawn_player`), death/respawn (`update_player_life`),
//! and bro switching / sprite sheet hot-swapping (`cycle_bro`, `apply_bro_switch`).

use crate::assets::bro_defs::{self, BroDef};
use crate::assets::{HudSprites, PlayerSprites, local_assets_dir};
use crate::audio::{Sfx, emit_sfx};
use crate::extraction::ExtractionState;
use crate::hud::{HudAvatar, HudGrenadePip};
use crate::level::LevelData;
use crate::parallax::TILE;
use crate::terrain::{OneWayPlatforms, TerrainGrid, move_on_floors, standing_on_floor};
use crate::vfx::{VfxEvent, emit_vfx};

use super::movement::{apply_ground_friction, frame_rect};
use super::parachute::Parachute;
use super::*;

pub fn spawn_player(
    commands: &mut Commands,
    sprites: &PlayerSprites,
    level: &LevelData,
    bro: &BroDef,
) -> Entity {
    let spawn = Vec2::new(
        level.spawn_tile.0 as f32 * TILE,
        level.spawn_tile.1 as f32 * TILE,
    );
    let body = commands
        .spawn((
            Sprite {
                image: sprites.body.clone(),
                rect: Some(frame_rect(0, 0)),
                custom_size: Some(Vec2::splat(BODY_SIZE)),
                ..default()
            },
            Transform::from_xyz(spawn.x, spawn.y + SPRITE_OFFSET_Y, Z_PLAYER),
            Visibility::Hidden,
            PlayerIntro { pending: true },
            PlayerLife::default(),
            PlayerMelee::default(),
            Player {
                fire_counter: 0.07,
                special_ammo: starting_ammo(bro),
                ..Player::standing(spawn)
            },
        ))
        .id();
    commands.spawn((
        GunVisual,
        Sprite {
            image: sprites.gun.clone(),
            rect: Some(frame_rect(0, 0)),
            custom_size: Some(Vec2::splat(BODY_SIZE)),
            ..default()
        },
        Transform::from_xyz(spawn.x, spawn.y + SPRITE_OFFSET_Y, Z_PLAYER + 0.1),
        Visibility::Hidden,
    ));
    commands.spawn((
        IndianaWhipVisual,
        Sprite {
            image: sprites.special.clone().unwrap_or_default(),
            custom_size: Some(Vec2::new(64.0, 8.0)),
            ..default()
        },
        Transform::from_xyz(spawn.x, spawn.y + 8.0, Z_PLAYER + 0.05),
        Visibility::Hidden,
    ));
    // `Player1Bubble` is a child of the hero at local (1, 15) in original
    // feet-space; our transform is already feet + SPRITE_OFFSET_Y (15).
    commands.entity(body).with_children(|parent| {
        parent.spawn((
            Sprite {
                image: sprites.indicator.clone(),
                custom_size: Some(Vec2::splat(BODY_SIZE)),
                ..default()
            },
            // SpriteSM vertices span local y 0..32 (origin at bottom).
            Transform::from_xyz(1.0, 16.0, 1.0),
            Visibility::Hidden,
            PlayerBubble::default(),
        ));
    });
    body
}

/// Handles the death delay, lives--, HUD update, checkpoint respawn and first-
/// appearance cutscene/roster switch for the respawned bro.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_player_life(
    time: Res<Time>,
    (grid, platforms): (Option<Res<TerrainGrid>>, Option<Res<OneWayPlatforms>>),
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mut lives: ResMut<PlayerLives>,
    hud: Res<HudSprites>,
    mut pending: ResMut<PendingBroSwitch>,
    active: Option<Res<ActiveBroDef>>,
    mut buffs: Option<ResMut<ActiveSpecialBuffs>>,
    mut unlocks: Option<ResMut<BroUnlocks>>,
    settings: Option<Res<crate::save::GameSettings>>,
    mut fail: ResMut<crate::flow::MissionFail>,
    extraction: Option<Res<ExtractionState>>,
    impaled: Query<(), (With<Player>, With<crate::spikes::Impaled>)>,
    mut set: ParamSet<(
        Query<&mut Sprite, With<crate::hud::HudLivesText>>,
        Query<&mut Sprite, With<crate::hud::HudAvatar>>,
        Query<
            (
                &mut PlayerLife,
                &mut Player,
                &mut Transform,
                &mut Sprite,
                &mut Visibility,
                &mut Parachute,
            ),
            Without<GunVisual>,
        >,
        Query<(&mut Transform, &mut Visibility), With<GunVisual>>,
    )>,
) {
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    let on_spikes = !impaled.is_empty();
    let (dead, hit_applied, grounded, feet_y) = {
        let mut pq = set.p2();
        let Ok((mut life, player, tf, ..)) = pq.single_mut() else {
            return;
        };
        if life.invuln > 0.0 {
            life.invuln = (life.invuln - dt).max(0.0);
        }
        (
            life.dead,
            life.hit_applied,
            player.grounded || on_spikes,
            tf.translation.y - SPRITE_OFFSET_Y,
        )
    };
    if !dead {
        return;
    }
    // Nothing shields him from the abyss.
    if !hit_applied
        && feet_y >= -TILE * 3.0
        && let Some(b) = buffs.as_deref_mut()
        && let Ok((mut life, ..)) = set.p2().single_mut()
        && b.hug.shields(&mut life)
    {
        return;
    }
    if !hit_applied
        && feet_y >= -TILE * 3.0
        && let Ok((mut life, _, _, _, _, mut chute)) = set.p2().single_mut()
        && chute.shields(&mut life)
    {
        return;
    }
    // `SnakeBroskin.Damage`: lethal hit while a HologramDecoy is active cancels
    // death and automatically teleports Snake to his Hologram!
    if !hit_applied
        && active.as_deref().is_some_and(|a| a.0.id == 9)
        && let Some(b) = buffs.as_deref_mut()
        && b.snake_holo_active
        && !b.snake_fade_to_holo
    {
        if let Ok((mut life, mut player, ..)) = set.p2().single_mut() {
            life.dead = false;
            life.hit_applied = false;
            life.invuln = life.invuln.max(bros::snake::TELEPORT_FADE_TIME + 0.15);
            player.vel = Vec2::ZERO;
        }
        b.snake_glider_active = false;
        b.snake_flipping_off = false;
        b.snake_fade_to_holo = true;
        b.snake_fade_timer = bros::snake::TELEPORT_FADE_TIME;
        return;
    }
    // `BoondockBro.ReduceLives` -> `SwitchToLeadBro`: if Lead Bro takes lethal
    // damage (not out-of-bounds) while Trailing Bro is alive, Trailing Bro takes
    // over seamlessly (zero lives spent!) and enters ENRAGED MODE (`5.6 s`, `4×`
    // fire rate, `1.5×` speed).
    if !hit_applied
        && active.as_deref().is_some_and(|a| a.0.id == 15)
        && let Some(b) = buffs.as_deref_mut()
        && b.boondock_trail_alive
    {
        let mut old_pos = Vec2::ZERO;
        let mut oob = false;
        if let Ok((_, _, tf, ..)) = set.p2().single_mut() {
            old_pos = tf.translation.truncate();
            oob = old_pos.y < -32.0;
        }
        if !oob {
            let promote_pos = b.boondock_trail_pos;
            emit_sfx(&mut sfx, Sfx::Hurt);
            emit_vfx(
                &mut vfx,
                VfxEvent::BloodBurst {
                    pos: old_pos,
                    count: 10,
                    big: true,
                },
            );
            if let Ok((mut life, mut player, mut tf, ..)) = set.p2().single_mut() {
                life.dead = false;
                life.hit_applied = false;
                player.vel = Vec2::ZERO;
                tf.translation.x = promote_pos.x;
                tf.translation.y = promote_pos.y + SPRITE_OFFSET_Y;
                bros::boondock::trigger_enraged(b, promote_pos, Some(&mut life));
            }
            b.boondock_lead_is_murphy = !b.boondock_lead_is_murphy;
            b.boondock_trail_alive = false;
            b.boondock_promote_trail = true;
            return;
        }
    }
    // Falling into a bottomless chasm (`feet_y < -TILE * 3.0`) always kills
    // the hero and deducts a life rather than letting slam/resurrection hooks
    // cancel death.
    if !hit_applied
        && feet_y >= -TILE * 3.0
        && let Some(a) = active.as_deref()
        && let Some(b) = buffs.as_deref_mut()
        && let Ok((mut life, mut player, _, mut body, ..)) = set.p2().single_mut()
        && bros::intercept_death(a.0.id, b, &mut life, &mut player, dt)
    {
        if life.dead {
            body.rect = Some(frame_rect(if grounded { 5 } else { 4 }, 0));
            for (_, mut gv) in &mut set.p3() {
                *gv = Visibility::Hidden;
            }
        }
        return;
    }
    if !hit_applied {
        // `PlayerHasDiedRPC` -> `Player.RemoveLife`: the life is spent at the
        // moment of death, HUD shows LIVES N and the skull avatar, and the
        // body switches to the original death frame (col 4 falling / col 5
        // grounded; `AnimateDeath`).
        lives.0 = lives.0.saturating_sub(1);
        if settings.as_deref().is_some_and(|s| s.mode.is_ironbro())
            && let Some(a) = active.as_deref()
            && let Some(u) = unlocks.as_deref_mut()
        {
            u.mark_ironbro_dead(a.0.id);
            if !u.has_alive_ironbro() {
                lives.0 = 0;
            }
        }
        emit_sfx(&mut sfx, Sfx::Hurt);
        let digit = (lives.0 as usize).min(9);
        if let Some(handle) = hud.lives.get(digit) {
            for mut text in &mut set.p0() {
                text.image = handle.clone();
            }
        }
        for mut avatar in &mut set.p1() {
            avatar.image = hud.dead_avatar.clone();
        }
        {
            let mut pq = set.p2();
            if let Ok((mut life, _player, tf, mut body, vis, _)) = pq.single_mut() {
                life.hit_applied = true;
                body.rect = Some(frame_rect(if grounded { 5 } else { 4 }, 0));
                // A hero who has melted does not bleed.
                if *vis != Visibility::Hidden {
                    emit_vfx(
                        &mut vfx,
                        VfxEvent::BloodBurst {
                            pos: tf.translation.truncate(),
                            count: 10,
                            big: true,
                        },
                    );
                }
            }
        }
        for (_, mut gv) in &mut set.p3() {
            *gv = Visibility::Hidden;
        }
    }
    let timer = {
        let mut pq = set.p2();
        let Ok((mut life, mut player, mut tf, mut body, ..)) = pq.single_mut() else {
            return;
        };
        // Let a corpse fall if airborne OR if the floor beneath it was destroyed.
        if let Some(grid) = grid.as_deref().filter(|_| !on_spikes) {
            let floors = platforms.as_deref().map_or(&[][..], |all| &all.0);
            let pos = tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
            if player.grounded && !standing_on_floor(grid, floors, pos, TERRAIN_HALF.x) {
                player.grounded = false;
                body.rect = Some(frame_rect(4, 0));
            }
            if !player.grounded {
                player.vel.x = apply_ground_friction(player.vel.x, dt);
                player.vel.y = (player.vel.y - GRAVITY * dt).max(-400.0);
                let step = player.vel * dt;
                let (moved, _, hit_y) = move_on_floors(grid, floors, pos, TERRAIN_HALF, step);
                tf.translation.x = moved.x;
                tf.translation.y = moved.y + SPRITE_OFFSET_Y;
                if (hit_y && player.vel.y < 0.0)
                    || standing_on_floor(grid, floors, moved, TERRAIN_HALF.x)
                {
                    player.grounded = true;
                    player.vel = Vec2::ZERO;
                    body.rect = Some(frame_rect(5, 0));
                }
            }
        }
        life.timer -= dt;
        life.timer
    };
    if timer > 0.0 {
        return;
    }
    if lives.0 == 0 {
        if !fail.active && !extraction.is_some_and(|end| end.is_over()) {
            fail.active = true;
            fail.timer = 0.0;
            fail.overlay_spawned = false;
            fail.restart = false;
        }
        return;
    }
    let mut respawn_pos = Vec2::ZERO;
    {
        let mut pq = set.p2();
        if let Ok((mut life, mut player, mut tf, mut body, mut vis, mut chute)) = pq.single_mut() {
            life.dead = false;
            life.timer = 0.0;
            life.invuln = START_SAFE;
            life.hit_applied = false;
            reset_to_spawn(&mut player, &mut tf);
            chute.call();
            body.rect = Some(frame_rect(0, 0));
            respawn_pos = tf.translation.truncate();
            *vis = Visibility::Inherited;
        }
    }
    for (mut gtf, mut gv) in &mut set.p3() {
        gtf.translation.x = respawn_pos.x;
        gtf.translation.y = respawn_pos.y;
        *gv = Visibility::Inherited;
    }
    for mut avatar in &mut set.p1() {
        avatar.image = hud.avatar.clone();
    }
    let current = active.map(|a| a.0).unwrap_or(bro_defs::BROS[0]);
    let ironbro = settings.as_deref().is_some_and(|s| s.mode.is_ironbro());
    // `Player.RespawnBro(swappingBro: false)` (`Player.cs:483-489`):
    // respawn strictly from already-unlocked bros; never unlock or play an intro.
    let next = if let Some(u) = unlocks.as_deref_mut() {
        u.select_next_bro_for_mode(current.id, false, ironbro).0
    } else {
        current
    };
    // He is at his place already.
    pending.0 = Some(next);
    pending.1 = false;
}

/// Next `BroDef` in the 48-slot roster (cycles back to 0).
pub fn next_bro_def(def: BroDef) -> BroDef {
    let pos = bro_defs::BROS
        .iter()
        .position(|b| b.id == def.id)
        .unwrap_or(0);
    bro_defs::BROS[(pos + 1) % bro_defs::BROS.len()]
}

/// `Tab` debug switch: queues the next playable BroDef in the roster.
pub fn cycle_bro(
    input: Res<PlayerInput>,
    active: Res<ActiveBroDef>,
    mut pending: ResMut<PendingBroSwitch>,
) {
    if input.cycle_bro_just_pressed {
        let cur = pending.0.unwrap_or(active.0);
        pending.0 = Some(next_bro_def(cur));
        pending.1 = true;
    }
}

/// Applies a queued bro swap: sheets, HUD portrait/icons/pips, respawn.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn apply_bro_switch(
    mut commands: Commands,
    mut pending: ResMut<PendingBroSwitch>,
    mut images: ResMut<Assets<Image>>,
    mut sprites: ResMut<PlayerSprites>,
    mut active: ResMut<ActiveBroDef>,
    mut hud: ResMut<HudSprites>,
    mut buffs: Option<ResMut<ActiveSpecialBuffs>>,
    mut set: ParamSet<(
        Query<
            (
                &mut Player,
                &mut Transform,
                &mut Sprite,
                Option<&PlayerIntro>,
                Option<&mut Visibility>,
                Option<&mut PlayerLife>,
            ),
            Without<GunVisual>,
        >,
        Query<(&mut Transform, &mut Sprite, Option<&mut Visibility>), With<GunVisual>>,
        Query<&mut Sprite, With<HudAvatar>>,
        Query<(&HudGrenadePip, &mut Sprite, &mut Visibility)>,
    )>,
    mut bubbles: Query<&mut PlayerBubble>,
) {
    if pending.0.is_none() {
        return;
    }
    if set
        .p0()
        .iter()
        .any(|(_, _, _, intro, ..)| intro.is_some_and(|i| i.pending))
    {
        return;
    }
    let Some(def) = pending.0.take() else {
        return;
    };
    let at_spawn = std::mem::take(&mut pending.1);
    active.0 = def;
    if let Some(b) = buffs.as_deref_mut() {
        bros::burt_brommer::despawn_markers(&mut commands, &mut b.burt_brommer);
        if at_spawn {
            b.clear_modes();
        } else {
            b.clear_modes_preserving_flex();
        }
    }
    let root = local_assets_dir();
    *sprites = PlayerSprites::load(&root, &mut images, &def);
    hud.refresh(&root, &mut images, &def);
    let mut synced_pos = None;
    let ammo = starting_ammo(&def);
    {
        let mut player_q = set.p0();
        if let Ok((mut player, mut tf, mut body, _, vis, life)) = player_q.single_mut() {
            if at_spawn {
                reset_to_spawn(&mut player, &mut tf);
            } else {
                reset_state(&mut player);
            }
            if let Some(mut life) = life {
                life.invuln = life.invuln.max(START_SAFE);
            }
            player.special_ammo = ammo;
            body.image = sprites.body.clone();
            body.rect = Some(frame_rect(0, 0));
            body.color = Color::WHITE;
            if let Some(mut v) = vis {
                *v = Visibility::Inherited;
            }
            synced_pos = Some(tf.translation.truncate());
        }
    }
    {
        let mut gun_q = set.p1();
        if let Ok((mut gtf, mut gun, gvis)) = gun_q.single_mut() {
            gun.image = sprites.gun.clone();
            gun.rect = Some(frame_rect(0, 0));
            gun.custom_size = Some(Vec2::splat(BODY_SIZE));
            gun.color = Color::WHITE;
            if let Some(mut gv) = gvis {
                *gv = Visibility::Inherited;
            }
            if let Some(p) = synced_pos {
                gtf.translation.x = p.x;
                gtf.translation.y = p.y;
            }
        }
    }
    {
        let mut avatar_q = set.p2();
        if let Ok(mut avatar) = avatar_q.single_mut() {
            avatar.image = hud.avatar.clone();
        }
    }
    for (pip, mut sprite, mut vis) in set.p3().iter_mut() {
        sprite.image = hud.grenade.clone();
        *vis = if pip.0 < ammo as usize {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
    for mut bubble in &mut bubbles {
        *bubble = PlayerBubble::default();
        bubble.show();
    }
}
