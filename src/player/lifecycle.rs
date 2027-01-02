//! Hero spawning (`spawn_player`, `spawn_player_for_slot`), death/respawn
//! (`update_player_life`), and bro switching / sprite sheet hot-swapping
//! (`cycle_bro`, `apply_bro_switch`) across 1–4 local co-op slots.

use crate::assets::bro_defs::{self, BroDef};
use crate::assets::{HudSprites, PlayerSprites, local_assets_dir};
use crate::audio::Sfx;
use crate::coop::{CoopArt, CoopPendingSwitches, CoopState, MAX_LOCAL_PLAYERS, PlayerSlot};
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
    spawn_player_for_slot(commands, sprites, level, bro, PlayerSlot::P1, None, true)
}

/// Spawns one local co-op player entity along with its `GunVisual`,
/// `IndianaWhipVisual`, and `PlayerBubble`, all tagged with `slot`.
#[allow(clippy::too_many_arguments)]
pub fn spawn_player_for_slot(
    commands: &mut Commands,
    sprites: &PlayerSprites,
    level: &LevelData,
    bro: &BroDef,
    slot: PlayerSlot,
    at_pos: Option<Vec2>,
    pending_intro: bool,
) -> Entity {
    let spawn = at_pos.unwrap_or_else(|| {
        Vec2::new(
            level.spawn_tile.0 as f32 * TILE,
            level.spawn_tile.1 as f32 * TILE,
        )
    });
    let z_off = slot.0 as f32 * 0.25;
    let vis = if pending_intro {
        Visibility::Hidden
    } else {
        Visibility::Inherited
    };
    let mut life = PlayerLife::default();
    if !pending_intro {
        life.invuln = START_SAFE;
    }
    let mut player = Player {
        fire_counter: 0.07,
        special_ammo: starting_ammo(bro),
        ..Player::standing(spawn)
    };
    if !pending_intro && at_pos.is_some() {
        player.vel = Vec2::new(0.0, 120.0);
        player.grounded = false;
        player.action = Action::Air;
    }
    let body = commands
        .spawn((
            Sprite {
                image: sprites.body.clone(),
                rect: Some(frame_rect(0, 0)),
                custom_size: Some(Vec2::splat(BODY_SIZE)),
                ..default()
            },
            Transform::from_xyz(spawn.x, spawn.y + SPRITE_OFFSET_Y, Z_PLAYER + z_off),
            vis,
            slot,
            PlayerIntro {
                pending: pending_intro,
            },
            life,
            PlayerMelee::default(),
            player,
        ))
        .id();
    commands.spawn((
        GunVisual,
        slot,
        Sprite {
            image: sprites.gun.clone(),
            rect: Some(frame_rect(0, 0)),
            custom_size: Some(Vec2::splat(BODY_SIZE)),
            ..default()
        },
        Transform::from_xyz(spawn.x, spawn.y + SPRITE_OFFSET_Y, Z_PLAYER + z_off + 0.1),
        vis,
    ));
    commands.spawn((
        IndianaWhipVisual,
        slot,
        Sprite {
            image: sprites.special.clone().unwrap_or_default(),
            custom_size: Some(Vec2::new(64.0, 8.0)),
            ..default()
        },
        Transform::from_xyz(spawn.x, spawn.y + 8.0, Z_PLAYER + z_off + 0.05),
        Visibility::Hidden,
    ));
    let mut bubble = PlayerBubble::default();
    if !pending_intro {
        bubble.show();
    }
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
            if pending_intro {
                Visibility::Hidden
            } else {
                Visibility::Inherited
            },
            slot,
            bubble,
        ));
    });
    body
}

/// Handles per-player death delay, lives--, HUD update, checkpoint/teammate
/// respawn, rescue-cage revivals, and Mission Fail once all joined players are
/// out of lives.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_player_life(
    time: Res<Time>,
    (grid, platforms): (Option<Res<TerrainGrid>>, Option<Res<OneWayPlatforms>>),
    (mut sfx, mut voices, mut vfx): (
        Option<ResMut<Messages<Sfx>>>,
        Option<ResMut<Voices>>,
        Option<ResMut<Messages<VfxEvent>>>,
    ),
    mut lives: ResMut<PlayerLives>,
    coop: CoopState,
    hud: Res<HudSprites>,
    mut pending: ResMut<PendingBroSwitch>,
    (active, mut buffs, mut unlocks, settings): (
        Option<Res<ActiveBroDef>>,
        Option<ResMut<ActiveSpecialBuffs>>,
        Option<ResMut<BroUnlocks>>,
        Option<Res<crate::save::GameSettings>>,
    ),
    mut fail: ResMut<crate::flow::MissionFail>,
    extraction: Option<Res<ExtractionState>>,
    impaled: Query<Entity, (With<Player>, With<crate::spikes::Impaled>)>,
    mut set: ParamSet<(
        Query<(Option<&PlayerSlot>, &mut Sprite), With<crate::hud::HudLivesText>>,
        Query<(Option<&PlayerSlot>, &mut Sprite), With<crate::hud::HudAvatar>>,
        Query<
            (
                Entity,
                Option<&PlayerSlot>,
                &mut PlayerLife,
                &mut Player,
                &mut Transform,
                &mut Sprite,
                &mut Visibility,
                &mut Parachute,
            ),
            Without<GunVisual>,
        >,
        Query<(Option<&PlayerSlot>, &mut Transform, &mut Visibility), With<GunVisual>>,
    )>,
) {
    let CoopState {
        mut roster,
        art: coop_art,
        pending: mut coop_pending,
        mut revive_queue,
        buffs: mut coop_buffs,
    } = coop;
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    let ironbro = settings.as_deref().is_some_and(|s| s.mode.is_ironbro());

    // 1. Apply any rescue-cage teammate revivals queued by `update_rescue`.
    let revivals: Vec<(u8, Vec2, BroDef)> = revive_queue
        .as_deref_mut()
        .map(|q| std::mem::take(&mut q.pending))
        .unwrap_or_default();
    for (rev_slot, at_feet, next_bro) in revivals {
        let mut revived_pos = None;
        for (_, slot_opt, mut life, mut player, mut tf, mut body, mut vis, _) in &mut set.p2() {
            if slot_opt.copied().unwrap_or(PlayerSlot::P1).0 != rev_slot {
                continue;
            }
            life.dead = false;
            life.timer = 0.0;
            life.invuln = START_SAFE;
            life.hit_applied = false;
            reset_state(&mut player);
            tf.translation.x = at_feet.x;
            tf.translation.y = at_feet.y + SPRITE_OFFSET_Y;
            body.rect = Some(frame_rect(0, 0));
            *vis = Visibility::Inherited;
            revived_pos = Some(tf.translation.truncate());
        }
        if let Some(pos) = revived_pos {
            for (gs, mut gtf, mut gv) in &mut set.p3() {
                if gs.copied().unwrap_or(PlayerSlot::P1).0 == rev_slot {
                    gtf.translation.x = pos.x;
                    gtf.translation.y = pos.y;
                    *gv = Visibility::Inherited;
                }
            }
            let slot_hud = if rev_slot == 0 {
                &*hud
            } else {
                coop_art
                    .as_deref()
                    .and_then(|a| a.hud(rev_slot))
                    .unwrap_or(&*hud)
            };
            for (ps, mut avatar) in &mut set.p1() {
                if ps.copied().unwrap_or(PlayerSlot::P1).0 == rev_slot {
                    avatar.image = slot_hud.avatar.clone();
                }
            }
            if rev_slot == 0 {
                pending.0 = Some(next_bro);
                pending.1 = false;
            } else if let Some(cp) = coop_pending.as_deref_mut() {
                cp.queue(rev_slot, next_bro, false);
            }
        }
    }

    // Snapshot alive teammates' positions so a respawning co-op bro can drop
    // beside the lead teammate when one is alive.
    let mut lead_alive: Option<Vec2> = None;
    let mut player_entities: Vec<(Entity, u8)> = Vec::new();
    for (ent, slot_opt, mut life, _, tf, ..) in &mut set.p2() {
        let slot = slot_opt.copied().unwrap_or(PlayerSlot::P1).0;
        if life.invuln > 0.0 {
            life.invuln = (life.invuln - dt).max(0.0);
        }
        if !life.dead {
            let feet = tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
            if lead_alive.is_none_or(|best| feet.x > best.x) {
                lead_alive = Some(feet);
            }
        }
        player_entities.push((ent, slot));
    }

    let mut any_ready_to_fail = false;

    for (ent, slot) in player_entities {
        let on_spikes = impaled.get(ent).is_ok();
        let slot_def = if slot == 0 {
            active.as_deref().map(|a| a.0)
        } else {
            coop_art.as_deref().and_then(|a| a.def(slot))
        };
        let slot_hud = if slot == 0 {
            &*hud
        } else {
            coop_art
                .as_deref()
                .and_then(|a| a.hud(slot))
                .unwrap_or(&*hud)
        };

        let (dead, hit_applied, grounded, feet_y) = {
            let mut pq = set.p2();
            let Ok((_, _, life, player, tf, ..)) = pq.get_mut(ent) else {
                continue;
            };
            (
                life.dead,
                life.hit_applied,
                player.grounded || on_spikes,
                tf.translation.y - SPRITE_OFFSET_Y,
            )
        };
        if !dead {
            continue;
        }

        // Nothing shields him from the abyss.
        if !hit_applied
            && feet_y >= -TILE * 3.0
            && let Some(p1) = buffs.as_deref_mut()
            && let Ok((_, _, mut life, ..)) = set.p2().get_mut(ent)
            && CoopBuffs::get_mut(slot, p1, coop_buffs.as_deref_mut())
                .hug
                .shields(&mut life)
        {
            continue;
        }
        if !hit_applied
            && feet_y >= -TILE * 3.0
            && let Ok((_, _, mut life, _, _, _, _, mut chute)) = set.p2().get_mut(ent)
            && chute.shields(&mut life)
        {
            continue;
        }
        // `SnakeBroskin.Damage`: lethal hit while a HologramDecoy is active cancels
        // death and automatically teleports Snake to his Hologram!
        if !hit_applied
            && slot_def.is_some_and(|d| d.id == 9)
            && let Some(p1) = buffs.as_deref_mut()
        {
            let b = CoopBuffs::get_mut(slot, p1, coop_buffs.as_deref_mut());
            if b.snake_holo_active && !b.snake_fade_to_holo {
                if let Ok((_, _, mut life, mut player, ..)) = set.p2().get_mut(ent) {
                    life.dead = false;
                    life.hit_applied = false;
                    life.invuln = life.invuln.max(bros::snake::TELEPORT_FADE_TIME + 0.15);
                    player.vel = Vec2::ZERO;
                }
                b.snake_glider_active = false;
                b.snake_flipping_off = false;
                b.snake_fade_to_holo = true;
                b.snake_fade_timer = bros::snake::TELEPORT_FADE_TIME;
                continue;
            }
        }
        // `BoondockBro.ReduceLives` -> `SwitchToLeadBro`.
        if !hit_applied
            && slot_def.is_some_and(|d| d.id == 15)
            && let Some(p1) = buffs.as_deref_mut()
            && CoopBuffs::get(slot, p1, coop_buffs.as_deref()).boondock_trail_alive
        {
            let b = CoopBuffs::get_mut(slot, p1, coop_buffs.as_deref_mut());
            let mut old_pos = Vec2::ZERO;
            let mut oob = false;
            if let Ok((_, _, _, _, tf, ..)) = set.p2().get_mut(ent) {
                old_pos = tf.translation.truncate();
                oob = old_pos.y < -32.0;
            }
            if !oob {
                let promote_pos = b.boondock_trail_pos;
                emit_voice(&mut sfx, &mut voices, PlayerSlot(slot), Sfx::Hurt);
                emit_vfx(
                    &mut vfx,
                    VfxEvent::BloodBurst {
                        pos: old_pos,
                        count: 10,
                        big: true,
                    },
                );
                if let Ok((_, _, mut life, mut player, mut tf, ..)) = set.p2().get_mut(ent) {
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
                continue;
            }
        }
        if !hit_applied
            && feet_y >= -TILE * 3.0
            && let Some(d) = slot_def
            && let Some(p1) = buffs.as_deref_mut()
            && let Ok((_, _, mut life, mut player, _, mut body, ..)) = set.p2().get_mut(ent)
            && bros::intercept_death(
                d.id,
                CoopBuffs::get_mut(slot, p1, coop_buffs.as_deref_mut()),
                &mut life,
                &mut player,
                dt,
            )
        {
            if life.dead {
                body.rect = Some(frame_rect(if grounded { 5 } else { 4 }, 0));
                for (gs, _, mut gv) in &mut set.p3() {
                    if gs.copied().unwrap_or(PlayerSlot::P1).0 == slot {
                        *gv = Visibility::Hidden;
                    }
                }
            }
            continue;
        }

        if !hit_applied {
            let mut rem_lives = if let Some(r_mut) = roster.as_deref_mut() {
                if slot == 0 {
                    // Sync external test mutations to `PlayerLives` into slot 0 first.
                    r_mut.set_lives(0, lives.0 as i32);
                }
                let next_l = r_mut.add_lives(slot, -1) as u32;
                r_mut.record_death(slot);
                if slot == 0 {
                    lives.0 = next_l;
                }
                next_l
            } else {
                lives.0 = lives.0.saturating_sub(1);
                lives.0
            };
            if ironbro
                && let Some(d) = slot_def
                && let Some(u) = unlocks.as_deref_mut()
            {
                u.mark_ironbro_dead(d.id);
                if !u.has_alive_ironbro() {
                    rem_lives = 0;
                    if slot == 0 {
                        lives.0 = 0;
                    }
                    if let Some(r_mut) = roster.as_deref_mut() {
                        r_mut.set_lives(slot, 0);
                    }
                }
            }
            emit_voice(&mut sfx, &mut voices, PlayerSlot(slot), Sfx::Hurt);
            let digit = (rem_lives as usize).min(9);
            if let Some(handle) = slot_hud.lives.get(digit) {
                for (ps, mut text) in &mut set.p0() {
                    if ps.copied().unwrap_or(PlayerSlot::P1).0 == slot {
                        text.image = handle.clone();
                    }
                }
            }
            for (ps, mut avatar) in &mut set.p1() {
                if ps.copied().unwrap_or(PlayerSlot::P1).0 == slot {
                    avatar.image = slot_hud.dead_avatar.clone();
                }
            }
            if let Ok((_, _, mut life, _, tf, mut body, vis, _)) = set.p2().get_mut(ent) {
                life.hit_applied = true;
                body.rect = Some(frame_rect(if grounded { 5 } else { 4 }, 0));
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
            for (gs, _, mut gv) in &mut set.p3() {
                if gs.copied().unwrap_or(PlayerSlot::P1).0 == slot {
                    *gv = Visibility::Hidden;
                }
            }
        }

        let timer = {
            let mut pq = set.p2();
            let Ok((_, _, mut life, mut player, mut tf, mut body, ..)) = pq.get_mut(ent) else {
                continue;
            };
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
            continue;
        }

        let slot_lives = if let Some(r_ref) = roster.as_deref() {
            if slot == 0 {
                lives.0
            } else {
                r_ref.lives(slot) as u32
            }
        } else {
            lives.0
        };
        if slot_lives == 0 {
            any_ready_to_fail = true;
            continue;
        }

        // Respawn this slot (near lead alive teammate in co-op, else at checkpoint).
        if let Some(r_mut) = roster.as_deref_mut() {
            r_mut.mark_alive(slot);
        }
        let mut respawn_pos = Vec2::ZERO;
        if let Ok((_, _, mut life, mut player, mut tf, mut body, mut vis, mut chute)) =
            set.p2().get_mut(ent)
        {
            life.dead = false;
            life.timer = 0.0;
            life.invuln = START_SAFE;
            life.hit_applied = false;
            if let Some(anchor) = lead_alive {
                reset_state(&mut player);
                tf.translation.x = anchor.x;
                tf.translation.y = anchor.y + 24.0 + SPRITE_OFFSET_Y;
            } else {
                reset_to_spawn(&mut player, &mut tf);
            }
            chute.call();
            body.rect = Some(frame_rect(0, 0));
            respawn_pos = tf.translation.truncate();
            *vis = Visibility::Inherited;
        }
        for (gs, mut gtf, mut gv) in &mut set.p3() {
            if gs.copied().unwrap_or(PlayerSlot::P1).0 == slot {
                gtf.translation.x = respawn_pos.x;
                gtf.translation.y = respawn_pos.y;
                *gv = Visibility::Inherited;
            }
        }
        for (ps, mut avatar) in &mut set.p1() {
            if ps.copied().unwrap_or(PlayerSlot::P1).0 == slot {
                avatar.image = slot_hud.avatar.clone();
            }
        }
        let current = slot_def.unwrap_or(bro_defs::BROS[0]);
        let next = if let Some(u) = unlocks.as_deref_mut() {
            u.select_next_bro_for_mode(current.id, false, ironbro).0
        } else {
            current
        };
        if slot == 0 {
            pending.0 = Some(next);
            pending.1 = false;
        } else if let Some(cp) = coop_pending.as_deref_mut() {
            cp.queue(slot, next, false);
        }
    }

    if any_ready_to_fail && !fail.active && !extraction.is_some_and(|end| end.is_over()) {
        let all_gone = roster.as_deref().map_or_else(
            || lives.0 == 0,
            |r| r.all_dead() && !r.any_lives_remaining() && lives.0 == 0,
        );
        if all_gone {
            fail.active = true;
            fail.timer = 0.0;
            fail.overlay_spawned = false;
            fail.restart = false;
        }
    }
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

/// Applies queued bro swaps across all local player slots (sheets, HUD
/// portrait/icons/pips, respawn).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn apply_bro_switch(
    mut commands: Commands,
    mut pending: ResMut<PendingBroSwitch>,
    mut coop_pending: Option<ResMut<CoopPendingSwitches>>,
    mut images: ResMut<Assets<Image>>,
    mut sprites: ResMut<PlayerSprites>,
    mut active: ResMut<ActiveBroDef>,
    mut hud: ResMut<HudSprites>,
    mut coop_art: Option<ResMut<CoopArt>>,
    (mut buffs, mut coop_buffs): (
        Option<ResMut<ActiveSpecialBuffs>>,
        Option<ResMut<CoopBuffs>>,
    ),
    net: Option<Res<crate::net::NetSession>>,
    mut set: ParamSet<(
        Query<
            (
                Option<&PlayerSlot>,
                &mut Player,
                &mut Transform,
                &mut Sprite,
                Option<&PlayerIntro>,
                Option<&mut Visibility>,
                Option<&mut PlayerLife>,
            ),
            Without<GunVisual>,
        >,
        Query<
            (
                Option<&PlayerSlot>,
                &mut Transform,
                &mut Sprite,
                Option<&mut Visibility>,
            ),
            With<GunVisual>,
        >,
        Query<(Option<&PlayerSlot>, &mut Sprite), With<HudAvatar>>,
        Query<(
            Option<&PlayerSlot>,
            &HudGrenadePip,
            &mut Sprite,
            &mut Visibility,
        )>,
    )>,
    mut bubbles: Query<(Option<&PlayerSlot>, &mut PlayerBubble)>,
) {
    let is_client = net.as_deref().is_some_and(|n| n.is_client());
    let any_pending_intro = !is_client
        && set
            .p0()
            .iter()
            .any(|(_, _, _, _, intro, ..)| intro.is_some_and(|i| i.pending));
    if any_pending_intro {
        return;
    }

    let mut queued: [Option<(BroDef, bool)>; MAX_LOCAL_PLAYERS] = [None; MAX_LOCAL_PLAYERS];
    if let Some(def) = pending.0.take() {
        let at_spawn = std::mem::take(&mut pending.1);
        queued[0] = Some((def, at_spawn));
    }
    if let Some(cp) = coop_pending.as_deref_mut() {
        for (slot, entry) in queued.iter_mut().enumerate() {
            if let Some(req) = cp.take(slot as u8) {
                *entry = Some(req);
            }
        }
    }
    if queued.iter().all(Option::is_none) {
        return;
    }

    let root = local_assets_dir();
    for (slot_idx, req) in queued.into_iter().enumerate() {
        let Some((def, at_spawn)) = req else {
            continue;
        };
        let slot = slot_idx as u8;
        if let Some(p1) = buffs.as_deref_mut() {
            let b = CoopBuffs::get_mut(slot, p1, coop_buffs.as_deref_mut());
            bros::burt_brommer::despawn_markers(&mut commands, &mut b.burt_brommer);
            if at_spawn {
                b.clear_modes();
            } else {
                b.clear_modes_preserving_flex();
            }
        }
        let (body_img, gun_img, avatar_img, grenade_img) = if slot == 0 {
            active.0 = def;
            *sprites = PlayerSprites::load(&root, &mut images, &def);
            hud.refresh(&root, &mut images, &def);
            (
                sprites.body.clone(),
                sprites.gun.clone(),
                hud.avatar.clone(),
                hud.grenade.clone(),
            )
        } else {
            let slot_sprites = PlayerSprites::load_for_slot(&root, &mut images, &def, slot);
            let slot_hud = HudSprites::load(&root, &mut images, &def);
            let out = (
                slot_sprites.body.clone(),
                slot_sprites.gun.clone(),
                slot_hud.avatar.clone(),
                slot_hud.grenade.clone(),
            );
            if let Some(art) = coop_art.as_deref_mut() {
                art.set_slot(slot, def, slot_sprites, slot_hud);
            }
            out
        };

        let mut synced_pos = None;
        let ammo = starting_ammo(&def);
        for (ps, mut player, mut tf, mut body, _, vis, life) in &mut set.p0() {
            if ps.copied().unwrap_or(PlayerSlot::P1).0 != slot {
                continue;
            }
            if at_spawn {
                reset_to_spawn(&mut player, &mut tf);
            } else {
                reset_state(&mut player);
            }
            if let Some(mut life) = life {
                life.invuln = life.invuln.max(START_SAFE);
            }
            player.special_ammo = ammo;
            body.image = body_img.clone();
            body.rect = Some(frame_rect(0, 0));
            body.color = Color::WHITE;
            if let Some(mut v) = vis {
                *v = Visibility::Inherited;
            }
            synced_pos = Some(tf.translation.truncate());
        }
        for (gs, mut gtf, mut gun, gvis) in &mut set.p1() {
            if gs.copied().unwrap_or(PlayerSlot::P1).0 != slot {
                continue;
            }
            gun.image = gun_img.clone();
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
        for (ps, mut avatar) in &mut set.p2() {
            if ps.copied().unwrap_or(PlayerSlot::P1).0 == slot {
                avatar.image = avatar_img.clone();
            }
        }
        for (ps, pip, mut sprite, mut vis) in &mut set.p3() {
            if ps.copied().unwrap_or(PlayerSlot::P1).0 == slot {
                sprite.image = grenade_img.clone();
                *vis = if pip.0 < ammo as usize {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                };
            }
        }
        for (ps, mut bubble) in &mut bubbles {
            if ps.copied().unwrap_or(PlayerSlot::P1).0 == slot {
                *bubble = PlayerBubble::default();
                bubble.show();
            }
        }
    }
}
