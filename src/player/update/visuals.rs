//! Action state / animation cadence selection, body and gun sprite updates,
//! stride dust/treads, and zipline sparks.

use crate::assets::PlayerSprites;
use crate::assets::bro_defs::BroDef;
use crate::coop::PlayerSlot;
use crate::footsteps::{Walker, emit_tread};
use crate::input::PlayerInput;
use crate::vfx::emit_vfx;
use crate::ziplines::{self, Ride};

use super::super::bros::{
    self, anderbro, ash, boondock, brade, brobocop, brochete, brodell, brohard, brominator,
    broracus, dredd, indiana, rambro, snake,
};
use super::super::movement::*;
use super::super::*;
use super::FrameStats;
use super::combat::FiringOutcome;
use super::melee::MeleeState;
use super::motion::{MoveFacing, MovementOutcome};

pub(super) struct ActionOutcome {
    pub(super) reaching: bool,
    pub(super) ride: Option<Ride>,
    pub(super) climbs_cable: bool,
    pub(super) action_changed: bool,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn update_action_and_cadence(
    player: &mut Player,
    def: &BroDef,
    fb: &PlayerFeedback,
    input: &PlayerInput,
    stats: &FrameStats,
    ms: &MeleeState,
    moved: &MovementOutcome,
) -> ActionOutcome {
    // --- Action state & animation cadence. ---
    // `AnimateWallAnticipation`: the knife is ready while the jump is still too
    // fast for a grip.
    let reaching = moved.touched_wall != 0
        && player.wall_dir == 0
        && !player.grounded
        && (moved.climb_input.jump_held || moved.climb_input.move_y > 0.0 || player.vel.y > -30.0)
        && player.jump_hold <= 0.0
        && !input.fire_held;
    if reaching && !player.using_special && !ms.melee_active {
        let pulled = moved.new_pos.y + stats.knife_stab_height - player.last_knife_stab_y;
        if pulled > -1.0 && pulled < 16.0 {
            player.frame = WALL_PULL_FRAME;
        } else {
            if player.frame < 0 {
                player.knife_hand += 1;
            }
            player.frame = player.frame.clamp(0, 1);
        }
        player.frame_rate = WALL_REACH_FRAME_RATE;
    }
    let new_action = if player.on_ladder {
        Action::Ladder
    } else if player.wall_dir != 0 {
        if moved.wall_climbing {
            Action::WallClimb
        } else {
            Action::WallDrag
        }
    } else if reaching {
        Action::WallClimb
    } else if !player.grounded {
        Action::Air
    } else if player.ducking {
        if player.vel.x.abs() > 5.0 {
            Action::DuckRun
        } else {
            Action::DuckIdle
        }
    } else if player.vel.x.abs() > 5.0 {
        if fb.buffs.as_deref().is_some_and(|b| b.sprint.active) {
            Action::Sprint
        } else {
            Action::Run
        }
    } else {
        Action::Idle
    };
    let ride = fb.buffs.as_deref().and_then(|b| b.ride);
    let climbs_cable = ride.is_some_and(|ride| ride.climbs(input));
    let action_changed = new_action != player.action;
    if action_changed {
        player.action = new_action;
        // The original keeps `frame`/`counter` running across state changes;
        // only the states that own a cadence write `frameRate`.
    }
    if player.using_special {
        player.frame_rate =
            if def.id == 9 && fb.buffs.as_deref().is_some_and(|b| b.snake_flipping_off) {
                snake::FLIP_OFF_FRAME_RATE
            } else {
                SPECIAL_FRAME_RATE
            };
    } else if ride.is_some() {
        player.frame_rate = if climbs_cable { IDLE_FRAME_RATE } else { 0.075 };
    } else {
        match player.action {
            Action::Idle | Action::DuckIdle => player.frame_rate = IDLE_FRAME_RATE,
            Action::Run | Action::Sprint => {
                let slow = if stats.wire.is_some() { 2.0 } else { 1.0 };
                player.frame_rate = RUN_FRAME_RATE * slow;
            }
            Action::DuckRun => {
                player.frame_rate = if def.use_new_ducking_frames {
                    RUN_FRAME_RATE
                } else {
                    0.033
                };
            }
            Action::Ladder => {
                player.frame_rate = if !def.use_new_ladder_climbing_frames {
                    LADDER_FRAME_RATE
                } else if player.vel.y < 0.0 {
                    LADDER_DOWN_FRAME_RATE
                } else {
                    LADDER_UP_FRAME_RATE
                };
            }
            // Jumping and wall-drag keep whatever frameRate the previous state set.
            Action::Air | Action::WallDrag | Action::WallClimb => {}
        }
    }

    ActionOutcome {
        reaching,
        ride,
        climbs_cable,
        action_changed,
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn apply_body_and_gun_visuals(
    time: &Time,
    slot: PlayerSlot,
    player: &Player,
    def: &BroDef,
    sprites: &PlayerSprites,
    fb: &mut PlayerFeedback,
    input: &PlayerInput,
    melee: Option<&PlayerMelee>,
    transform: &mut Transform,
    body_sprite: &mut Sprite,
    body_vis: Option<&mut Visibility>,
    gun_q: &mut Query<
        (
            Option<&PlayerSlot>,
            &mut Transform,
            &mut Sprite,
            &mut Visibility,
        ),
        (With<GunVisual>, Without<Player>),
    >,
    stats: &FrameStats,
    ms: &MeleeState,
    mf: &MoveFacing,
    moved: &MovementOutcome,
    act: &ActionOutcome,
    firing: &FiringOutcome,
) {
    let new_pos = moved.new_pos;
    let is_minigun = def.id == 10;
    let is_brobocop = def.id == 11;

    // --- Apply transforms and sprite frames. ---
    transform.translation.x = new_pos.x;
    transform.translation.y = new_pos.y + SPRITE_OFFSET_Y;
    body_sprite.flip_x = player.facing < 0.0;
    let custom_body_look = fb
        .buffs
        .as_deref()
        .filter(|_| ms.flex_cell.is_none())
        .and_then(|b| bros::body_look(def.id, b, player));
    if let Some(look) = custom_body_look {
        if let Some(idx) = look.sheet
            && let Some(img) = sprites.extra.get(idx)
            && body_sprite.image != *img
        {
            body_sprite.image = img.clone();
        } else if look.sheet.is_none() && sprites.extra.contains(&body_sprite.image) {
            body_sprite.image = sprites.body.clone();
        }
    } else if sprites.extra.contains(&body_sprite.image) {
        body_sprite.image = sprites.body.clone();
    }
    // `IndianaBrones.SetWhipSprite` and `StartKnifeMelee`: `materialArmless`.
    let indiana_whip_windup = def.id == 12
        && fb
            .buffs
            .as_deref()
            .is_some_and(|b| b.whip_phase == WhipPhase::Windup && b.whip_gun_frame >= 1);
    let indiana_melee = melee
        .filter(|m| def.id == 12 && m.timer > 0.0)
        .map(|m| indiana::pickaxe_gun_frame(MELEE_DURATION - m.timer, m.in_wall));
    if (indiana_whip_windup || indiana_melee.is_some())
        && let Some(legs) = sprites.extra.get(indiana::EXTRA_ARMLESS)
    {
        body_sprite.image = legs.clone();
    }
    let (body_col, body_row) = if let Some(frame) = ms.throw_frame {
        // `AnimateThrowingHeldObject`.
        (17 + frame, 4)
    } else if let Some(cell) = ms.flex_cell {
        cell
    } else if let Some(look) = custom_body_look {
        look.cell
    } else if moved.brade_dashing
        && let Some(b) = fb.buffs.as_deref()
    {
        brade::dash_body_frame(b)
    } else if ms.brade_knife_active
        && let Some(b) = fb.buffs.as_deref()
    {
        brade::throwing_knife_body_frame(b)
    } else if ms.ash_melee_active
        && let Some(b) = fb.buffs.as_deref()
    {
        ash::melee_body_frame(b)
    } else if ms.brominator_melee_active
        && let Some(b) = fb.buffs.as_deref()
    {
        brominator::melee_body_frame(b)
    } else if ms.brobocop_melee_active
        && let Some(b) = fb.buffs.as_deref()
    {
        brobocop::melee_body_frame(b)
    } else if ms.broracus_melee_active
        && let Some(b) = fb.buffs.as_deref()
    {
        broracus::melee_body_frame(b)
    } else if bros::uses_knife(def.id)
        && let Some(b) = fb.buffs.as_deref()
        && b.rambro_knife_active
    {
        rambro::knife_body_frame(b)
    } else if def.id == 3
        && let Some(b) = fb.buffs.as_deref()
        && b.brodell_kick_active
    {
        brodell::roundhouse_body_frame(b)
    } else if matches!(def.id, 4 | 15)
        && let Some(b) = fb.buffs.as_deref()
        && b.brohard_whip_active
    {
        brohard::pistol_whip_body_frame(b)
    } else if def.id == 9
        && let Some(b) = fb.buffs.as_deref()
        && b.snake_bat_active
    {
        snake::bat_body_frame(b)
    } else if def.id == 16
        && let Some(b) = fb.buffs.as_deref()
        && b.brochete_melee_active
    {
        brochete::melee_body_frame(b)
    } else if ms.dredd_tazer_active
        && let Some(b) = fb.buffs.as_deref()
    {
        dredd::tazer_body_frame(b)
    } else if def.id == 14
        && player.grounded
        && player.vel.x.abs() < 5.0
        && fb
            .buffs
            .as_deref()
            .is_some_and(|b| b.anderbro_stamp_timer > 0.0)
        && let Some(b) = fb.buffs.as_deref()
    {
        anderbro::stamp_body_frame(b)
    } else if player.using_special {
        if def.id == 9 && fb.buffs.as_deref().is_some_and(|b| b.snake_flipping_off) {
            snake::flip_off_body_frame(player.frame)
        } else if def.id == 16
            && let Some(b) = fb.buffs.as_deref()
            && b.brochete_spray_active
        {
            brochete::spray_body_frame(b)
        } else {
            // AnimateSpecial (useNewThrowingFrames = 1): cols 17..24 row 4.
            (17 + player.frame.clamp(0, 7) as usize, 4)
        }
    } else if act.climbs_cable {
        (11 + player.frame.max(0) as usize % 12, 3)
    } else if act.ride.is_some() {
        (23 + player.frame.clamp(0, 5) as usize, 3)
    } else if def.id == 9 && fb.buffs.as_deref().is_some_and(|b| b.snake_glider_active) {
        snake::glider_body_frame(player.vel)
    } else {
        match player.action {
            Action::WallDrag => wall_drag_frame(player.frame, player.knife_hand, player.vel.y),
            Action::WallClimb => {
                let climbed = new_pos.y + stats.knife_stab_height - player.last_knife_stab_y;
                wall_climb_frame(player.frame, player.knife_hand, climbed)
            }
            // `AnimateClimbingLadder` without the new ladder frames: row 0
            // strides while any direction is held, else the idle frame.
            Action::Ladder if !def.use_new_ladder_climbing_frames => {
                if input.move_x != 0.0 || input.move_y != 0.0 {
                    ((player.frame.max(0) % 4) as usize, 0)
                } else {
                    (0, 0)
                }
            }
            _ => body_frame_with_flags(
                player.action,
                player.frame,
                player.vel,
                def.use_new_ducking_frames,
            ),
        }
    };
    let acrobatic = fb
        .buffs
        .as_deref()
        .and_then(|b| b.acrobatics.body_cell(player));
    let (body_col, body_row) = match acrobatic {
        Some(cell)
            if custom_body_look.is_none()
                && !player.using_special
                && !ms.melee_active
                && ms.throw_frame.is_none() =>
        {
            cell
        }
        _ => (body_col, body_row),
    };
    let acrobatic_shown = acrobatic == Some((body_col, body_row));
    body_sprite.rect = Some(frame_rect(body_col, body_row));
    let piloting_tank = def.id == 33
        && fb
            .buffs
            .as_deref()
            .is_some_and(|b| b.tank_bro.piloting.is_some());
    if piloting_tank {
        if let Some(v) = body_vis {
            *v = Visibility::Hidden;
        }
        body_sprite.color = Color::NONE;
    } else {
        if let Some(v) = body_vis
            && *v == Visibility::Hidden
        {
            *v = Visibility::Inherited;
        }
        if stats.boondock_enraged {
            body_sprite.color = boondock::enraged_tint(time.elapsed_secs());
        } else if (def.id == 15 || body_sprite.color == Color::NONE)
            && body_sprite.color != Color::WHITE
        {
            body_sprite.color = Color::WHITE;
        }
    }

    // One who touches a wall in the air is still jumping for the original (`ActionState`).
    let on_wall = matches!(player.action, Action::WallDrag | Action::WallClimb);
    let is_drawn_anew = mf.frame_changed || act.action_changed && !on_wall;
    if is_drawn_anew
        && !piloting_tank
        && let Some(dust) = stride_dust(player, def, new_pos, (body_col, body_row))
    {
        emit_vfx(&mut fb.vfx, dust);
    }
    let holds_way = input.move_x != 0.0 || input.move_y != 0.0;
    if is_drawn_anew
        && !piloting_tank
        && let Some(what) = stride(player, def, (body_col, body_row), holds_way)
    {
        emit_tread(&mut fb.treads, Walker::Hero(slot), what, new_pos);
    }
    if let Some(ride) = act.ride.filter(|ride| ride.is_sliding && mf.frame_changed) {
        emit_vfx(&mut fb.vfx, ziplines::spray(&ride, new_pos, player.facing));
    }

    if let Some((_, mut gun_tf, mut gun_sprite, mut gun_vis)) = gun_q
        .iter_mut()
        .find(|(gs, ..)| gs.copied().unwrap_or(PlayerSlot::P1) == slot)
    {
        // Only the new ladder frames put the gun away while climbing.
        let gun_on_ladder = !def.use_new_ladder_climbing_frames;
        let mut gun_player = player.clone();
        gun_player.on_ladder &= !gun_on_ladder;
        if act.reaching {
            gun_player.wall_dir = moved.touched_wall;
        }
        let custom_gun_look = fb
            .buffs
            .as_deref()
            .and_then(|b| bros::gun_look(def.id, b, &gun_player));
        let off = act.ride.map_or_else(
            || gun_offset(player.action, player.vel.y),
            |ride| ride.gun_at,
        );
        let gun_cell_at = |cell| match act.ride {
            Some(_) => ziplines::free_hand(def.id, cell),
            None => cell,
        };
        if acrobatic_shown || ms.throw_frame.is_some() || ms.flex_cell.is_some() || act.climbs_cable
        {
            *gun_vis = Visibility::Hidden;
        } else if let Some(look) = custom_gun_look {
            if look.hidden {
                *gun_vis = Visibility::Hidden;
            } else {
                *gun_vis = Visibility::Inherited;
                let desired_img = look
                    .sheet
                    .and_then(|idx| sprites.extra.get(idx))
                    .unwrap_or(&sprites.gun);
                if gun_sprite.image != *desired_img {
                    gun_sprite.image = desired_img.clone();
                }
                gun_sprite.custom_size = Some(look.size);
                gun_sprite.flip_x = player.facing < 0.0;
                gun_tf.translation.x = new_pos.x + (off.x + look.offset.x) * player.facing;
                gun_tf.translation.y = new_pos.y + SPRITE_OFFSET_Y + off.y + look.offset.y;
                let cell = gun_cell_at(look.cell);
                gun_sprite.rect = Some(Rect::new(
                    cell.0 as f32 * look.size.x,
                    cell.1 as f32 * look.size.y,
                    (cell.0 + 1) as f32 * look.size.x,
                    (cell.1 + 1) as f32 * look.size.y,
                ));
                if gun_sprite.color != Color::WHITE {
                    gun_sprite.color = Color::WHITE;
                }
            }
        } else {
            if sprites.extra.contains(&gun_sprite.image) {
                gun_sprite.image = sprites.gun.clone();
            }
            let ash_rampage_gun = def.id == 13 && stats.rampage_on;
            let snake_glider_hides_gun =
                def.id == 9 && fb.buffs.as_deref().is_some_and(|b| b.snake_glider_active);
            let hands_in_dash = moved.anderbro_airdash
                && !player.using_special
                && !ms.melee_active
                && fb
                    .buffs
                    .as_deref()
                    .is_some_and(|b| anderbro::dash_shows_hands(b, player));
            let gun_shown = (firing.gun_ready || hands_in_dash)
                && gun_player.wall_dir == 0
                && (gun_on_ladder || !player.on_ladder);
            if (!gun_shown || snake_glider_hides_gun)
                && indiana_melee.is_none()
                && !indiana_whip_windup
                && !moved.brade_dashing
                && !ash_rampage_gun
            {
                *gun_vis = Visibility::Hidden;
            } else if indiana_whip_windup && let Some(b) = fb.buffs.as_deref() {
                indiana::update_whip_gun_sprite(
                    player,
                    b,
                    new_pos,
                    &mut gun_tf,
                    &mut gun_sprite,
                    &mut gun_vis,
                );
            } else {
                *gun_vis = Visibility::Inherited;
                gun_sprite.custom_size = Some(Vec2::splat(BODY_SIZE));
                let gun_x_bias = match def.id {
                    6 | 14 => 4.0,
                    16 => brochete::GUN_X_OFFSET,
                    _ => 0.0,
                };
                gun_tf.translation.x = new_pos.x + (off.x + gun_x_bias) * player.facing;
                gun_tf.translation.y = new_pos.y + SPRITE_OFFSET_Y + off.y;
                gun_sprite.flip_x = player.facing < 0.0;
                let gun_cell = if let Some(cell) = indiana_melee {
                    cell
                } else if moved.brade_dashing
                    && let Some(b) = fb.buffs.as_deref()
                {
                    brade::dash_gun_frame(b)
                } else if ash_rampage_gun && let Some(b) = fb.buffs.as_deref() {
                    ash::rampage_gun_frame(b)
                } else if def.id == 14
                    && let Some(b) = fb.buffs.as_deref()
                    && let Some(f) = anderbro::gun_frame(player, b)
                {
                    f
                } else if is_minigun && let Some(b) = fb.buffs.as_deref() {
                    brominator::minigun_gun_frame(player, b, firing.fire)
                } else if player.gun_frame > 0 {
                    (player.gun_frame as usize, 0)
                } else if matches!(player.action, Action::DuckRun) {
                    // AnimateActualDuckingRunning: SetGunSprite(8 + frame % 8, 1).
                    (8 + (player.frame.max(0) % 8) as usize, 1)
                } else if player.action.is_run() {
                    ((player.frame.max(0) % 8) as usize, 1)
                } else {
                    (0, 0)
                };
                let (gun_col, gun_row) = gun_cell_at(gun_cell);
                gun_sprite.rect = Some(frame_rect(gun_col, gun_row));
                if is_brobocop
                    && let Some(b) = fb.buffs.as_deref()
                    && b.brobocop_charging
                {
                    gun_sprite.color = brobocop::charge_gun_color(b, time.elapsed_secs());
                } else if stats.boondock_enraged {
                    gun_sprite.color = boondock::enraged_tint(time.elapsed_secs());
                } else if gun_sprite.color != Color::WHITE {
                    gun_sprite.color = Color::WHITE;
                }
            }
        }
    }
}
