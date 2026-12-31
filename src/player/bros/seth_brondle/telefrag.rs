use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::parallax::TILE;
use crate::terrain::{TerrainGrid, collides_solid_centered};
use crate::vfx::{VfxEvent, emit_vfx};

use super::super::super::specials::TeleportFx;
use super::super::super::{TERRAIN_HALF, Z_BULLET};
use super::super::{BroCtx, spawn_strike};
use super::{
    EXTRA_TELEPORT_IN, OPEN_SPOT_BACK_STEPS, OPEN_SPOT_GROUND_SNAP, OPEN_SPOT_UP_STEPS,
    SethBrondleState, TELEFRAG_COOLDOWN, TELEFRAG_DAMAGE, TELEFRAG_FALLBACK_ENEMY_RANGE,
    TELEFRAG_FORCE, TELEFRAG_FREE_DIST, TELEFRAG_MAX_ANGLE_DEG, TELEFRAG_RANGE,
    TELEFRAG_STRIKE_HALF, TELEFRAG_UP_JUMP_HOLD, TELEFRAG_UP_VY, TELEPORT_FX_DURATION,
    TELEPORT_FX_FRAMES, TELEPORT_FX_OFFSET, TELEPORT_FX_SIZE, with_state,
};

fn spot_is_open(grid: &TerrainGrid, feet: Vec2) -> bool {
    let world = grid.world_size();
    if world.x <= 0.0
        || world.y <= 0.0
        || feet.x < TERRAIN_HALF.x
        || feet.x > world.x - TERRAIN_HALF.x
        || feet.y < 0.0
        || feet.y + TERRAIN_HALF.y * 2.0 > world.y
    {
        return false;
    }
    !collides_solid_centered(grid, feet + Vec2::new(0.0, TERRAIN_HALF.y), TERRAIN_HALF)
}

fn snap_down_to_ground(grid: &TerrainGrid, feet: Vec2, max_drop: f32) -> Vec2 {
    if grid.width == 0 || grid.height == 0 {
        return feet;
    }
    let col = ((feet.x + TILE * 0.5) / TILE).floor() as i32;
    if col < 0 || col >= grid.width as i32 {
        return feet;
    }
    let start_row =
        (((feet.y + 1.0 + TILE * 0.5) / TILE).floor() as i32).clamp(0, grid.height as i32 - 1);
    let min_y = feet.y - max_drop;
    for row in (0..=start_row).rev() {
        let top = row as f32 * TILE + TILE * 0.5;
        if top < min_y {
            break;
        }
        if grid.is_solid(col, row) && top <= feet.y + 1.0 {
            let snapped = Vec2::new(feet.x, top);
            if spot_is_open(grid, snapped) {
                return snapped;
            }
            break;
        }
    }
    feet
}

/// Searches for a free teleport destination around `target` (`BrondleFly.SearchForOpenSpot`,
/// `BrondleFly.cs:351-395`): tries up to `5` cells up, then up to `6` cells back toward the
/// hero along `-dir`, snapping down up to `32 px` to solid ground.
///
/// Guarantees that any returned `Some(pos)` keeps the full hero feet box
/// (`TERRAIN_HALF` centered at `pos + (0, TERRAIN_HALF.y)`) strictly outside solid cells.
pub fn find_open_spot(grid: &TerrainGrid, target: Vec2, dir: Vec2) -> Option<Vec2> {
    let d = if dir.length_squared() > 1e-6 {
        dir.normalize()
    } else {
        Vec2::X
    };
    let mut pos = target;
    let mut found = false;
    for _ in 0..OPEN_SPOT_UP_STEPS {
        if spot_is_open(grid, pos) {
            found = true;
            break;
        }
        pos.y += TILE;
    }
    if !found {
        for step in 1..=OPEN_SPOT_BACK_STEPS {
            let cand = target - d * (step as f32 * TILE);
            if spot_is_open(grid, cand) {
                pos = cand;
                found = true;
                break;
            }
        }
    }
    if !found {
        return None;
    }
    let snapped = snap_down_to_ground(grid, pos, OPEN_SPOT_GROUND_SNAP);
    if spot_is_open(grid, snapped) {
        Some(snapped)
    } else if spot_is_open(grid, pos) {
        Some(pos)
    } else {
        None
    }
}

/// Spawns `BrondleFly_teleport` (out) or `BrondleFly_teleport In` (in) vertical strip overlay.
fn spawn_teleport_overlay(commands: &mut Commands, image: Handle<Image>, feet: Vec2, facing: f32) {
    let pos = feet + Vec2::new(TELEPORT_FX_OFFSET.x * facing, TELEPORT_FX_OFFSET.y);
    commands.spawn((
        TeleportFx {
            timer: TELEPORT_FX_DURATION,
            duration: TELEPORT_FX_DURATION,
            frames: TELEPORT_FX_FRAMES,
            frame_w: TELEPORT_FX_SIZE.x,
            frame_h: TELEPORT_FX_SIZE.y,
        },
        Sprite {
            image,
            rect: Some(Rect::new(0.0, 0.0, TELEPORT_FX_SIZE.x, TELEPORT_FX_SIZE.y)),
            custom_size: Some(TELEPORT_FX_SIZE),
            flip_x: facing < 0.0,
            ..default()
        },
        Transform::from_xyz(pos.x, pos.y, Z_BULLET),
    ));
}

/// Executes `BrondleFly.TeleFrag` (`BrondleFly.cs:257-349`).
fn execute_telefrag(ctx: &mut BroCtx, st: &mut SethBrondleState) {
    let old_pos = ctx.pos;
    st.camera_from = old_pos;
    st.camera_lerp = 0.0;

    let raw_dir = Vec2::new(ctx.input.move_x, ctx.input.move_y);
    let dir = if raw_dir.length_squared() > 1e-4 {
        raw_dir.normalize()
    } else {
        Vec2::new(ctx.player.facing, 0.0)
    };

    let mut target_pos = old_pos + dir * TELEFRAG_RANGE;
    let enemies: Vec<(Entity, Vec2)> = ctx
        .fb
        .strikes
        .as_deref()
        .map(|s| s.enemies.clone())
        .unwrap_or_default();

    // 1) Best living enemy within `(80, 80)` and `50°` of `dir` (`BrondleFly.cs:271-286`).
    let mut best_angle = TELEFRAG_MAX_ANGLE_DEG;
    let mut target_enemy: Option<(Entity, Vec2)> = None;
    for &(e, e_feet) in &enemies {
        if (e_feet.x - old_pos.x).abs() <= TELEFRAG_RANGE
            && (e_feet.y - old_pos.y).abs() <= TELEFRAG_RANGE
        {
            let delta = e_feet - old_pos;
            let angle = if delta.length_squared() < 1e-4 {
                0.0
            } else {
                delta
                    .normalize()
                    .dot(dir)
                    .clamp(-1.0, 1.0)
                    .acos()
                    .to_degrees()
            };
            if angle < best_angle {
                best_angle = angle;
                target_enemy = Some((e, e_feet));
            }
        }
    }

    // 2) Without one: `find_open_spot`, then check enemy within `32 px` of the free spot
    // (`BrondleFly.cs:288-308`).
    let mut found = false;
    if target_enemy.is_none() {
        if let Some(open) = find_open_spot(ctx.grid, target_pos, dir) {
            target_pos = open;
            found = true;
        }
        for &(e, e_feet) in &enemies {
            if (e_feet.x - target_pos.x).abs() <= TELEFRAG_FALLBACK_ENEMY_RANGE
                && (e_feet.y - target_pos.y).abs() <= TELEFRAG_FALLBACK_ENEMY_RANGE
            {
                target_enemy = Some((e, e_feet));
                found = true;
                break;
            }
        }
    } else {
        found = true;
    }

    // 3) Telefrag target kill (`BrondleFly.cs:310-322`): 500 force both ways, bloody sheet.
    if let Some((_, e_feet)) = target_enemy {
        target_pos = e_feet;
        spawn_strike(
            ctx.commands,
            "telefrag",
            e_feet + Vec2::new(0.0, 10.0),
            TELEFRAG_STRIKE_HALF,
            TELEFRAG_DAMAGE,
            4,
            Vec2::new(TELEFRAG_FORCE * ctx.player.facing, TELEFRAG_FORCE),
        );
        st.bloody = true;
        emit_sfx(&mut ctx.fb.sfx, Sfx::GibSplat);
        emit_sfx(&mut ctx.fb.sfx, Sfx::TeleportZap);
        if let Some(shake) = ctx.fb.shake.as_deref_mut() {
            shake.add(0.35);
        }
    }

    // 4) Teleport out overlay at origin (`BrondleFly.cs:323-324`).
    if let Some(out_img) = ctx.sprites.special.clone() {
        spawn_teleport_overlay(ctx.commands, out_img, old_pos, ctx.player.facing);
    }

    // 5) Move hero & spend ammo only when moving > 16 px on an axis (`BrondleFly.cs:325-332`).
    if found {
        if (target_pos.x - old_pos.x).abs() > TELEFRAG_FREE_DIST
            || (target_pos.y - old_pos.y).abs() > TELEFRAG_FREE_DIST
        {
            ctx.player.special_ammo = ctx.player.special_ammo.saturating_sub(1);
        }
        let world_w = ctx.grid.world_size().x;
        ctx.pos = Vec2::new(
            target_pos.x.clamp(
                TERRAIN_HALF.x,
                (world_w - TERRAIN_HALF.x).max(TERRAIN_HALF.x),
            ),
            target_pos.y,
        );
    }

    // 6) Post-blink velocity & Up-held lift (`BrondleFly.cs:333-342`).
    ctx.player.vel.x = 0.0;
    if ctx.input.move_y > 0.0 {
        ctx.player.jump_hold = TELEFRAG_UP_JUMP_HOLD;
        ctx.player.vel.y = TELEFRAG_UP_VY;
        ctx.player.grounded = false;
    } else {
        ctx.player.vel.y = 0.0;
    }
    st.hanging = false;

    // 7) Teleport in overlay at destination + audio (`BrondleFly.cs:343-346`).
    if let Some(in_img) = ctx.sprites.extra.get(EXTRA_TELEPORT_IN).cloned() {
        spawn_teleport_overlay(ctx.commands, in_img, ctx.pos, ctx.player.facing);
    }
    emit_vfx(
        &mut ctx.fb.vfx,
        VfxEvent::WhitePop {
            pos: ctx.pos + Vec2::new(0.0, 10.0),
        },
    );
    emit_sfx(&mut ctx.fb.sfx, Sfx::TeleportZap);

    ctx.player.using_special = false;
    ctx.player.special_thrown = false;
    ctx.player.frame = 0;
    ctx.player.frame_counter = 0.0;
}

/// Special attack hook (`TestVanDammeAnim.AnimateSpecial` + `BrondleFly.UseSpecial`,
/// `BrondleFly.cs:233-249`, `TestVanDammeAnim.cs:3505-3521`).
pub(crate) fn run_special(ctx: &mut BroCtx) -> bool {
    if !ctx.player.using_special {
        return true;
    }
    with_state(ctx, |ctx, st| {
        if ctx.player.frame >= 4 && !ctx.player.special_thrown {
            ctx.player.special_thrown = true;
            if ctx.player.special_ammo > 0 && st.blink_cooldown <= 0.0 {
                st.blink_cooldown = TELEFRAG_COOLDOWN;
                execute_telefrag(ctx, st);
                return;
            }
        }
        if ctx.player.frame >= 7 {
            ctx.player.using_special = false;
            ctx.player.special_thrown = false;
            ctx.player.frame = 0;
            ctx.player.frame_counter = 0.0;
        }
    });
    true
}
