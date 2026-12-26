//! Indiana Brones (`id = 12`) — authentic whip windup (`64x64`), wall-clipped
//! combat crack (`indierope.png`), overhead block grapple & pendulum swing
//! (`Whip.png`, serialized `IndianaBrones.prefab` physics), and instant
//! `.44 Magnum` `PressSpecial` (`BulletSnakeBroskin`).

use crate::assets::PlayerSprites;
use crate::assets::bro_defs::{self, BroDef};
use crate::audio::{Sfx, emit_sfx};
use crate::input::PlayerInput;
use crate::terrain::{
    CellDamageResult, TerrainGrid, damage_terrain_cell, move_and_collide, schedule_bridge_crumble,
    schedule_collapse_above, standing_on_solid,
};
use crate::vfx::{VfxEvent, emit_vfx};

use super::super::movement::{gun_offset, raycast_solid_terrain};
use super::super::weapons::spread_next;
use super::super::*;
use super::{damage_ground_range, spawn_strike, strike_wall};

pub(crate) const WHIP_RANGE: f32 = 128.0;
pub(crate) const WHIP_MIN_RANGE: f32 = 18.0;
pub(crate) const WHIP_OFFSET_Y: f32 = 8.0;

/// `IndianaBrones` (`id=12`) whip state machine (`WhipState` + `whippingAnimation`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WhipPhase {
    #[default]
    Inactive,
    /// 8-frame `64x64` overhead whip coil/crack (`12_gun.rgba` row `y = 64..128`,
    /// `0.02 s` per frame). Frame `2` runs `StartWhip()`; frame `0` runs `UseWhip()`.
    Windup,
    /// `WhipState.Attached`: grappling and swinging from an overhead block.
    Attached,
}

/// Dedicated visual entity for Indiana Brones's (`id=12`) extending wavy whip
/// (`indierope.png`) and taut grapple swing rope (`Whip.png`).
#[derive(Component)]
pub struct IndianaWhipVisual;

/// Exact `IndianaBrones.TryAttachToBlock` (`IndianaBrones.cs:1174-1251`):
/// sweeps 45 rays around `(facing, 1).normalize()` and picks the best overhead
/// solid block minimizing `distance + (1 - dot(diag, dir)) * 240`.
pub(crate) fn try_attach_whip_to_block(
    grid: &TerrainGrid,
    origin: Vec2,
    facing: f32,
) -> Option<(Vec2, usize, usize)> {
    let diag = Vec2::new(facing, 1.0).normalize();
    let up_lim = Vec2::new(0.1 * facing, 1.0).normalize();
    let fwd_lim = Vec2::new(facing, -0.1).normalize();
    let mut best: Option<(f32, Vec2, usize, usize)> = None;
    for i in 0..45 {
        let target = if i % 2 != 0 { fwd_lim } else { up_lim };
        let step_rad = (if i % 2 != 0 { 1.2 } else { 1.0 }) * (i as f32).to_radians();
        let cur_ang = diag.y.atan2(diag.x);
        let tgt_ang = target.y.atan2(target.x);
        let mut diff = tgt_ang - cur_ang;
        while diff > std::f32::consts::PI {
            diff -= std::f32::consts::TAU;
        }
        while diff < -std::f32::consts::PI {
            diff += std::f32::consts::TAU;
        }
        let ang = cur_ang + diff.clamp(-step_rad, step_rad);
        let dir = Vec2::new(ang.cos(), ang.sin()).normalize();
        let dot_45 = Vec2::new(dir.x.abs(), dir.y)
            .dot(Vec2::splat(std::f32::consts::FRAC_1_SQRT_2))
            .clamp(0.0, 1.0);
        let max_range = (WHIP_RANGE + WHIP_RANGE * 0.3 * (dot_45 * 3.4 - 2.4)).clamp(36.0, 166.0);
        if let Some((hit, col, row)) = raycast_solid_terrain(grid, origin, dir, max_range) {
            let delta = hit - origin;
            let dist = delta.length();
            if dist < WHIP_MIN_RANGE || hit.y < origin.y - 4.0 {
                continue;
            }
            let score = dist + (1.0 - diag.dot(delta / dist)) * 240.0;
            if best.is_none_or(|b| score < b.0) {
                best = Some((score, hit, col, row));
            }
        }
    }
    best.map(|(_, hit, col, row)| (hit, col, row))
}

pub(crate) fn detach_indiana_whip(player: &mut Player, b: &mut ActiveSpecialBuffs) {
    let p0 = b.whip_hit_point - Vec2::new(b.whip_angle.sin(), b.whip_angle.cos()) * b.whip_range;
    let next_ang = b.whip_angle + b.whip_rot_speed * 0.1;
    let p1 = b.whip_hit_point - Vec2::new(next_ang.sin(), next_ang.cos()) * b.whip_range;
    let dv = p1 - p0;
    if b.whip_rot_speed.abs() > 0.05 {
        player.vel.x = (dv.x * 9.0).clamp(-340.0, 340.0);
        player.vel.y = if dv.y > 0.0 { dv.y * 15.0 } else { dv.y * 6.0 }.clamp(-360.0, 380.0);
    }
    if b.whip_range < WHIP_MIN_RANGE + 8.0 {
        player.vel.y += 130.0;
    }
    b.whip_phase = WhipPhase::Inactive;
    b.whip_attach_cell = None;
    b.whip_rot_speed = 0.0;
    b.whip_release_boost = 0.25;
}

/// `IndianaBrones.PressSpecial` (`IndianaBrones.cs:1091-1127`): instant `.44 Magnum`
/// (`BulletSnakeBroskin`) usable while running, jumping, or swinging on the whip.
#[allow(clippy::too_many_arguments)]
pub(crate) fn fire_magnum_special(
    commands: &mut Commands,
    player: &mut Player,
    def: &BroDef,
    sprites: &PlayerSprites,
    fb: &mut PlayerFeedback,
    rng: &mut u32,
    pos: Vec2,
) {
    // `IndianaBrones.PressSpecial` (`IndianaBrones.cs:1091-1127`):
    // instant `.44 Magnum` shot (`BulletSnakeBroskin`: 800 px/s,
    // damage 15, non-explosive piercing slug, recoil ±50/+50, shake 0.4)
    // — works while running, jumping, or even swinging on the whip!
    player.special_ammo = player.special_ammo.saturating_sub(1);
    player.gun_frame = 3;
    player.gun_counter = 0.0;
    let sign = player.facing.signum();
    let origin = pos + Vec2::new(sign * 14.0, 9.0);
    let mut rdef = def.projectile;
    rdef.damage = 15;
    rdef.life = 0.5;
    rdef.explode_range = 0.0;
    rdef.max_penetrations = 8;
    let pimage = sprites.projectile.clone().unwrap_or_default();
    let vy = spread_next(rng) * 0.5;
    commands.spawn((
        Bullet {
            vel: Vec2::new(sign * 800.0, vy),
            life: rdef.life,
            anim_time: 0.0,
            def: rdef,
            pierce_left: 8,
            hit_cooldown: 0.0,
        },
        Sprite {
            image: pimage,
            rect: Some(Rect::new(0.0, 0.0, rdef.frame_w, rdef.frame_h)),
            custom_size: Some(Vec2::new(rdef.draw_w, rdef.draw_h)),
            flip_x: sign < 0.0,
            ..default()
        },
        Transform::from_xyz(origin.x, origin.y, Z_BULLET),
    ));
    emit_sfx(&mut fb.sfx, Sfx::Magnum);
    emit_vfx(
        &mut fb.vfx,
        VfxEvent::MuzzleFlash {
            pos: origin + Vec2::new(sign * 5.0, 0.0),
            facing: sign,
        },
    );
    if let Some(sh) = fb.shake.as_deref_mut() {
        sh.add(0.4);
    }
    if fb
        .buffs
        .as_deref()
        .is_none_or(|b| b.whip_phase != WhipPhase::Attached)
    {
        player.vel.x = (player.vel.x - sign * 50.0).clamp(-220.0, 220.0);
        player.vel.y = (player.vel.y + 50.0).min(240.0);
        player.grounded = false;
    }
}

/// Tick Indiana's whip timers and auto-detach if Fire is released, Indiana
/// climbs a ladder, or the anchored block is destroyed.
pub(crate) fn tick_whip_lifecycle(
    player: &mut Player,
    b: &mut ActiveSpecialBuffs,
    grid: &TerrainGrid,
    input: &PlayerInput,
    t: f32,
) {
    b.whip_last_time = (b.whip_last_time + t).min(5.0);
    b.whip_draw_timer = (b.whip_draw_timer - t).max(0.0);
    b.whip_release_boost = (b.whip_release_boost - t).max(0.0);
    if b.whip_draw_timer <= 0.0 && b.whip_phase == WhipPhase::Inactive {
        b.whip_deflect_half = 0.0;
    }
    if b.whip_phase == WhipPhase::Attached {
        let block_broken = b
            .whip_attach_cell
            .is_some_and(|(cx, cy)| !grid.is_solid(cx as i32, cy as i32));
        if !input.fire_held || player.on_ladder || block_broken {
            detach_indiana_whip(player, b);
        }
    }
}

/// `IndianaBrones.LateUpdate`: pendulum grapple swing movement step.
pub(crate) fn step_swing_movement(
    player: &mut Player,
    grid: &TerrainGrid,
    fb: &mut PlayerFeedback,
    input: &PlayerInput,
    new_pos: &mut Vec2,
    move_x: f32,
    t: f32,
) {
    // `IndianaBrones.LateUpdate` (`IndianaBrones.cs:225-385`): pendulum
    // grapple swing! `←/→` pumps the swing, `↑/↓` adjusts rope length,
    // `Jump` kicks into a high swing and reels in, releasing `Fire`
    // launches Indiana tangentially.
    player.wall_dir = 0;
    player.ducking = false;
    if let Some(b) = fb.buffs.as_deref_mut() {
        // Serialized `IndianaBrones.prefab` overrides (`CAB-c3d5d784...`, len=1240):
        // `rotationGravity = 11.0`, `rotationSwingForce = 3.38`, `rotationDrag = 0.8`,
        // `whipSwingLengthChangeSpeed = 144.0`, `jumpSwingRotationSpeed = 1.6`,
        // `jumpIntoSwingPullupSpeed = 110.0`.
        let origin = *new_pos + Vec2::new(0.0, WHIP_OFFSET_Y);
        let len_scale = 1.0 + (1.0 - b.whip_range / WHIP_RANGE);
        let mut acc = -b.whip_angle.clamp(-0.8, 0.8) * 11.0 * len_scale;
        let pump_scale = 1.0 + (1.0 - b.whip_range / WHIP_RANGE) * 3.5;
        if move_x < -0.1 {
            acc += 3.38 * pump_scale;
            player.facing = -1.0;
        } else if move_x > 0.1 {
            acc -= 3.38 * pump_scale;
            player.facing = 1.0;
        }
        if input.jump_just_pressed {
            b.whip_rot_speed = if b.whip_angle < 0.0 { -1.6 } else { 1.6 };
            b.whip_jump_swing_timer = 0.20;
        }
        if b.whip_jump_swing_timer > 0.0 {
            b.whip_jump_swing_timer = (b.whip_jump_swing_timer - t).max(0.0);
            b.whip_range = (b.whip_range - 110.0 * t).clamp(WHIP_MIN_RANGE, WHIP_RANGE);
        }
        if input.move_y > 0.2 {
            b.whip_range = (b.whip_range - 144.0 * t).clamp(WHIP_MIN_RANGE, WHIP_RANGE);
        } else if input.move_y < -0.2 {
            b.whip_range = (b.whip_range + 144.0 * t).clamp(WHIP_MIN_RANGE, WHIP_RANGE);
        }
        b.whip_rot_speed += acc * t;
        b.whip_rot_speed *= (1.0 - t * 0.8 * pump_scale).clamp(0.5, 1.0);
        b.whip_angle = (b.whip_angle + b.whip_rot_speed * t).clamp(-1.48, 1.48);

        let radial = Vec2::new(b.whip_angle.sin(), b.whip_angle.cos()) * b.whip_range;
        let target_origin = b.whip_hit_point - radial;
        let delta = target_origin - origin;
        let (moved, hit_x, hit_y) = move_and_collide(grid, *new_pos, TERRAIN_HALF, delta);
        let actual = moved - *new_pos;
        *new_pos = moved;
        player.vel = if t > 1e-4 { actual / t } else { Vec2::ZERO };
        if move_x.abs() <= 0.1 && player.vel.x.abs() > 25.0 {
            player.facing = player.vel.x.signum();
        }
        if hit_x || hit_y {
            let d_now = b.whip_hit_point - (*new_pos + Vec2::new(0.0, WHIP_OFFSET_Y));
            b.whip_range = d_now.length().clamp(WHIP_MIN_RANGE, WHIP_RANGE);
            b.whip_angle = d_now.x.atan2(d_now.y);
            b.whip_rot_speed *= -0.2;
        }
        let landed = standing_on_solid(grid, *new_pos, TERRAIN_HALF.x) && player.vel.y <= 0.0;
        player.grounded = landed;
        if landed && (b.whip_hit_point.y <= new_pos.y + 8.0 || input.move_y < -0.2) {
            detach_indiana_whip(player, b);
        }
    }
}

/// `IndianaBrones.UseFire`: begin the 8-frame `64x64` overhead whip windup.
pub(crate) fn start_whip_windup(player: &mut Player, fb: &mut PlayerFeedback) {
    if let Some(b) = fb.buffs.as_deref_mut()
        && b.whip_phase == WhipPhase::Inactive
    {
        b.whip_phase = WhipPhase::Windup;
        b.whip_from_jump = !player.grounded;
        b.whip_gun_frame = if b.whip_last_time < 0.133 { 6 } else { 8 };
        b.whip_gun_counter = 0.0;
        b.whip_last_time = 0.0;
        b.whip_attach_cell = None;
        b.whip_hit_cell = None;
        b.whip_extend_time = 0.0;
        if player.wall_dir != 0 {
            // `IndianaBrones.StartFiring`.
            b.whip_blast_x = -player.wall_dir as f32 * 190.0;
            player.vel.y += 70.0;
            player.wall_dir = 0;
        }
        emit_sfx(&mut fb.sfx, Sfx::Whip);
    }
}

/// Advance Indiana's whip windup, trigger `StartWhip` at frame 2 (overhead
/// grapple or wall-clipped raycast), and `UseWhip` at frame 0 (swing or crack).
#[allow(clippy::too_many_arguments)]
pub(crate) fn tick_whip_windup(
    commands: &mut Commands,
    player: &mut Player,
    grid: &mut TerrainGrid,
    fb: &mut PlayerFeedback,
    input: &PlayerInput,
    new_pos: Vec2,
    t: f32,
) {
    if let Some(b) = fb.buffs.as_deref_mut()
        && b.whip_phase == WhipPhase::Windup
    {
        let origin = new_pos + Vec2::new(0.0, WHIP_OFFSET_Y);
        if b.whip_gun_frame <= 2 {
            b.whip_extend_time += t * 3.0;
        }
        b.whip_gun_counter += t;
        while b.whip_gun_counter >= 0.02 && b.whip_phase == WhipPhase::Windup {
            b.whip_gun_counter -= 0.02;
            b.whip_gun_frame -= 1;
            if b.whip_gun_frame == 2 {
                // `IndianaBrones.StartWhip`: try overhead grapple if airborne
                // & holding Fire, else raycast solid terrain up to 102.4 px.
                b.whip_extend_time = 0.02;
                let attached = if (b.whip_from_jump || !player.grounded) && input.fire_held {
                    try_attach_whip_to_block(grid, origin, player.facing)
                } else {
                    None
                };
                if let Some((hit, cx, cy)) = attached {
                    b.whip_attach_cell = Some((cx, cy));
                    b.whip_hit_cell = Some((cx, cy));
                    b.whip_hit_point = hit;
                    b.whip_dir = (hit - origin).normalize_or_zero();
                    b.whip_range = origin.distance(hit).clamp(WHIP_MIN_RANGE, WHIP_RANGE);
                } else {
                    let dir = if !player.grounded && (input.jump_held || input.move_y > 0.3) {
                        Vec2::new(player.facing, 1.0).normalize()
                    } else {
                        Vec2::new(player.facing, 0.0)
                    };
                    b.whip_dir = dir;
                    let max_d = WHIP_RANGE * 0.8;
                    if let Some((hit, cx, cy)) = raycast_solid_terrain(grid, origin, dir, max_d) {
                        b.whip_hit_point = hit;
                        b.whip_hit_cell = Some((cx, cy));
                    } else {
                        b.whip_hit_point = origin + dir * max_d;
                        b.whip_hit_cell = None;
                    }
                }
            } else if b.whip_gun_frame <= 0 {
                // `IndianaBrones.UseWhip`: engage pendulum swing if attached &
                // Fire held, otherwise crack the whip along `origin..=hit_point`!
                if b.whip_attach_cell.is_some() && input.fire_held {
                    b.whip_phase = WhipPhase::Attached;
                    let to_anchor = b.whip_hit_point - origin;
                    b.whip_range = to_anchor.length().clamp(WHIP_MIN_RANGE, WHIP_RANGE);
                    b.whip_angle = to_anchor.x.atan2(to_anchor.y);
                    // `CalculateRotationBasedOnStartingVelocity` with the exact
                    // serialized `IndianaBrones.prefab` override
                    // `velocityToRopeAngularVelocityRatio = -8.0`.
                    let dir_v = Vec2::new(b.whip_angle.sin(), b.whip_angle.cos());
                    let tang = Vec2::new(dir_v.y, -dir_v.x);
                    let spd = player.vel.length();
                    let vn = if spd > 1.0 {
                        player.vel / spd
                    } else {
                        Vec2::ZERO
                    };
                    b.whip_rot_speed = ((tang.dot(vn) - (-tang).dot(vn)) / b.whip_range.max(18.0))
                        * -8.0
                        * spd.sqrt();
                    player.vel = Vec2::ZERO;
                } else {
                    b.whip_phase = WhipPhase::Inactive;
                    b.whip_attach_cell = None;
                    b.whip_draw_timer = 0.08;
                    b.whip_extend_time = 1.0;
                    let span = b.whip_hit_point - origin;
                    let dist = span.length().max(16.0);
                    let dir = span / dist;
                    let whip_def = bro_defs::ProjectileDef {
                        class: "None",
                        sprite: None,
                        frame_w: 16.0,
                        frame_h: 16.0,
                        frames: 1,
                        draw_w: 24.0,
                        draw_h: 16.0,
                        damage: 5,
                        life: 0.07,
                        size: 16.0,
                        affect_scenery: false,
                        wide: true,
                        horizontal: true,
                        explode_range: 0.0,
                        gravity: 0.0,
                        bounce_x: 0.0,
                        bounce_y: 0.0,
                        friction: 0.0,
                        max_penetrations: 8,
                    };
                    // Place whip hitboxes strictly inside `origin..=whip_hit_point`.
                    let count = ((dist / 28.0).ceil() as usize).clamp(1, 4);
                    for k in 1..=count {
                        let frac = k as f32 / count as f32;
                        let p = origin + dir * (dist * frac).min(dist - 4.0).max(8.0);
                        commands.spawn((
                            Bullet {
                                vel: dir * 60.0,
                                life: whip_def.life,
                                anim_time: 0.0,
                                def: whip_def,
                                pierce_left: 8,
                                hit_cooldown: 0.0,
                            },
                            Sprite {
                                color: Color::NONE,
                                custom_size: Some(Vec2::splat(16.0)),
                                ..default()
                            },
                            Transform::from_xyz(p.x, p.y, Z_BULLET),
                        ));
                    }
                    // `Map.HitProjectiles` + `Map.PanicUnits` along the whip span.
                    let mid = (origin + b.whip_hit_point) * 0.5;
                    b.deflect_timer = 0.16;
                    b.whip_deflect_center = mid;
                    b.whip_deflect_half = (dist * 0.5).max(16.0);
                    // `IndianaBrones.UseWhip` (`IndianaBrones.cs:626`).
                    emit_panic(
                        &mut fb.panics,
                        Vec2::new(mid.x, new_pos.y),
                        Vec2::new(span.x.abs() * 0.5, 12.0),
                        Flee::Side(player.facing.signum()),
                        1.0,
                    );
                    // `IndianaBrones.UseWhip` (line 587): deal `damage = 2` to struck terrain!
                    if let Some((tx, ty)) = b.whip_hit_cell
                        && let Some(hp) = fb.terrain_hp.as_deref_mut()
                    {
                        match damage_terrain_cell(grid, hp, tx, ty, 2) {
                            CellDamageResult::IgnitedBarrel => {}
                            CellDamageResult::Destroyed(raw) => {
                                if let Some(d) = fb.dirty.as_deref_mut() {
                                    d.0 = true;
                                }
                                if let Some(bp) = fb.bridges.as_deref_mut() {
                                    schedule_bridge_crumble(grid, bp, tx, ty, raw == 4);
                                }
                                if let Some(cp) = fb.collapses.as_deref_mut() {
                                    schedule_collapse_above(grid, cp, tx, ty, raw, 0.65);
                                }
                                emit_vfx(
                                    &mut fb.vfx,
                                    VfxEvent::TileChip {
                                        pos: b.whip_hit_point,
                                        wood: matches!(raw, 4 | 18),
                                        count: 4,
                                    },
                                );
                            }
                            CellDamageResult::Chipped(raw) => {
                                emit_vfx(
                                    &mut fb.vfx,
                                    VfxEvent::TileChip {
                                        pos: b.whip_hit_point,
                                        wood: matches!(raw, 4 | 18),
                                        count: 3,
                                    },
                                );
                            }
                            CellDamageResult::None => {}
                        }
                    }
                    if let Some(sh) = fb.shake.as_deref_mut() {
                        sh.add(0.18);
                    }
                }
            }
        }
    }
}

/// Render Indiana's pixel-exact `64x64` overhead whip windup frames (`y = 64..128` of `12_gun.rgba`).
pub(crate) fn update_whip_gun_sprite(
    player: &Player,
    b: &ActiveSpecialBuffs,
    new_pos: Vec2,
    gun_tf: &mut Transform,
    gun_sprite: &mut Sprite,
    gun_vis: &mut Visibility,
) {
    // `IndianaBrones.SetWhipSprite` (`IndianaBrones.cs:759-770, 819-820`):
    // `64x64` overhead whip frames `1..=8` at `y = 64..128` of `12_gun.rgba`.
    // Hat/torso sit 16 px below center in each 64x64 cell (`y=43..61` vs
    // `y=11..31` in 32x32 body), so `gun_tf.y` shifts up by exact `+16.0`.
    *gun_vis = Visibility::Inherited;
    let whip_col = (9 - b.whip_gun_frame).clamp(1, 8) as f32;
    let off = gun_offset(player.action, player.vel.y);
    gun_tf.translation.x = new_pos.x + off.x * player.facing;
    gun_tf.translation.y = new_pos.y + SPRITE_OFFSET_Y + 16.0 + off.y;
    gun_sprite.flip_x = player.facing < 0.0;
    gun_sprite.custom_size = Some(Vec2::splat(64.0));
    gun_sprite.rect = Some(Rect::new(
        whip_col * 64.0,
        64.0,
        (whip_col + 1.0) * 64.0,
        128.0,
    ));
    gun_sprite.color = Color::WHITE;
}

/// Gun-sheet cell of `IndianaBrones.AnimateMelee`: the pickaxe swing with the
/// torso, columns `17..=22` of row 0, or of row 1 once it is stuck in a wall.
/// `meleeCounter` starts at `-0.033`, frame 1 holds for another `0.0667 s`, and
/// frame 4 for `0.0334 s`.
pub(crate) fn pickaxe_gun_frame(elapsed: f32, in_wall: bool) -> (usize, usize) {
    let frame = [0.0667, 0.1667, 0.2, 0.2333, 0.3]
        .iter()
        .take_while(|&&end| elapsed >= end)
        .count();
    (17 + frame, usize::from(in_wall))
}

/// Frame 3 of `IndianaBrones.AnimateMelee`: hits one unit (`HitClosestUnit`) and
/// digs the ground. Returns `true` when the pickaxe hits the wall in front.
pub(crate) fn strike_pickaxe(
    commands: &mut Commands,
    grid: &mut TerrainGrid,
    fb: &mut PlayerFeedback,
    pos: Vec2,
    dir: f32,
) -> bool {
    const HALF: Vec2 = Vec2::new(14.0, 24.0);
    let center = pos + Vec2::new(dir * 8.0, 8.0);
    let force = Vec2::new(dir * 170.0, 300.0);
    spawn_strike(commands, "pickaxe", center, HALF, 4, 1, force);
    emit_sfx(&mut fb.sfx, Sfx::Melee);

    // The strike lands later in the frame, so look for its target here.
    let hits_unit = fb.strikes.as_deref().is_some_and(|sh| {
        sh.enemies.iter().any(|(_, feet)| {
            let body = *feet + Vec2::new(0.0, SPRITE_OFFSET_Y - 2.0);
            let reach = HALF + Vec2::new(9.0, 11.0);
            (body - center).abs().cmple(reach).all()
        })
    });
    let mut dig = |x: f32, y: f32| {
        let point = pos + Vec2::new(dir * x, y);
        damage_ground_range(commands, grid, fb, point, 8.0, 8)
    };
    let in_wall = dig(if hits_unit { 11.0 } else { 16.0 }, 11.0);
    if !in_wall && !hits_unit {
        let _ = dig(15.0, 4.0) || dig(9.0, 4.0);
    }
    // `BroBase.TryMeleeTerrain`.
    let from = pos + Vec2::new(-dir * 4.0, 4.0);
    let to = pos + Vec2::new(dir * 16.0, 4.0);
    strike_wall(commands, grid, fb, from, to, 2);
    in_wall
}

/// `IndianaBrones.DrawWhip`: update the dedicated whip visual entity (`Whip.png`
/// taut rope during `Attached` swing, or wall-clipped `indierope.png` during crack).
pub(crate) fn update_whip_visual(
    is_indiana: bool,
    b: &ActiveSpecialBuffs,
    sprites: &PlayerSprites,
    player_pos: Vec2,
    wtf: &mut Transform,
    wsp: &mut Sprite,
    wvis: &mut Visibility,
) {
    let origin = player_pos + Vec2::new(0.0, WHIP_OFFSET_Y);
    let span = b.whip_hit_point - origin;
    let dist = span.length();
    if is_indiana && b.whip_phase == WhipPhase::Attached && dist > 2.0 {
        *wvis = Visibility::Inherited;
        let rope_img = sprites
            .alt_special
            .clone()
            .or_else(|| sprites.special.clone())
            .unwrap_or_default();
        wsp.image = rope_img;
        wsp.rect = None;
        wsp.flip_x = false;
        wsp.custom_size = Some(Vec2::new(dist, 3.0));
        let mid = (origin + b.whip_hit_point) * 0.5;
        wtf.translation = Vec3::new(mid.x, mid.y, Z_PLAYER + 0.05);
        wtf.rotation = Quat::from_rotation_z(span.y.atan2(span.x));
    } else if is_indiana
        && ((b.whip_phase == WhipPhase::Windup && b.whip_gun_frame <= 2) || b.whip_draw_timer > 0.0)
        && dist > 2.0
    {
        *wvis = Visibility::Inherited;
        if let Some(wave_img) = sprites.special.clone() {
            wsp.image = wave_img;
        }
        let max_shown = dist.min(WHIP_RANGE);
        let shown = (b.whip_extend_time * 1280.0).clamp(max_shown.min(16.0), max_shown);
        wsp.rect = Some(Rect::new(128.0 - shown, 0.0, 128.0, 8.0));
        wsp.flip_x = false;
        wsp.custom_size = Some(Vec2::new(shown, 8.0));
        let dir = span / dist;
        let mid = origin + dir * (shown * 0.5);
        wtf.translation = Vec3::new(mid.x, mid.y, Z_PLAYER + 0.05);
        wtf.rotation = Quat::from_rotation_z(dir.y.atan2(dir.x));
    } else {
        *wvis = Visibility::Hidden;
    }
}
