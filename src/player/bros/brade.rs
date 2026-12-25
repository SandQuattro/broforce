//! Brade (`id = 6`, `Blade.cs` + `Blade.prefab` + `ThrowingKnife.prefab`):
//! - Primary: 6-frame katana slash (`enemySwordDamage = 5`, serialized
//!   `groundSwordDamage = 2` with dual wall raycasts + `+4 px` gun offset) and
//!   energy-gated bullet deflection (`deflectProjectilesEnergy` up to `0.45 s`).
//! - Special: instant `0.50 s` invulnerable horizontal katana dash (`240 px/s`,
//!   locked altitude, `0.30 s` post-dash invuln, continuous bullet deflection,
//!   `damage = 3` / `radius = 24` terrain carving, spinning blade cols `11..=18`,
//!   red-cape dash body cols `23..=24`, and fading afterimage trail).
//! - Custom Melee: `ThrowingKnife` (`row 6 cols 25..=31`, follow-up chaining,
//!   throws `special/6.rgba` at `xI + 250 * dir`, `damage = 3`, `size = 8`).

use crate::assets::PlayerSprites;
use crate::assets::bro_defs;
use crate::audio::{Sfx, emit_sfx};
use crate::parallax::TILE;
use crate::terrain::{
    CellDamageResult, TerrainGrid, damage_terrain_cell, move_and_collide, schedule_bridge_crumble,
    schedule_collapse_above,
};
use crate::vfx::{VfxEvent, emit_vfx};

use super::super::movement::{frame_rect, raycast_solid_terrain};
use super::super::*;

// Serialized `Blade.prefab` & `ThrowingKnife.prefab` constants:
pub(crate) const GROUND_SWORD_DAMAGE: i32 = 2;
pub(crate) const ENEMY_SWORD_DAMAGE: i32 = 5;
pub(crate) const DEFLECT_MAX_ENERGY: f32 = 0.45;
pub(crate) const DEFLECT_RECHARGE_RATE: f32 = 0.5;
pub(crate) const DASH_DURATION: f32 = 0.50;
pub(crate) const DASH_COOLDOWN: f32 = 0.55;
pub(crate) const DASH_SPEED: f32 = 240.0;
pub(crate) const DASH_TICK_STEP: f32 = 0.0333;
pub(crate) const DASH_FRAME_RATE: f32 = 0.025;
pub(crate) const DASH_GROUND_DAMAGE: i32 = 3;
pub(crate) const DASH_GROUND_RADIUS: f32 = 24.0;
pub(crate) const THROWING_KNIFE_SPEED: f32 = 250.0;
pub(crate) const THROWING_KNIFE_DAMAGE: i32 = 3;
pub(crate) const THROWING_KNIFE_LIFE: f32 = 0.25;

/// Translucent afterimage ghost left behind during Brade's katana dash
/// (`Blade.CreateFaderTrailInstance`).
#[derive(Component)]
pub struct BradeAfterimage {
    pub timer: f32,
    pub max_time: f32,
}

/// Apply `Blade.DealDamageToGround` to one terrain cell (igniting barrels and
/// scheduling bridge/ceiling collapses on destruction).
fn damage_cell_with_sword(
    commands: &mut Commands,
    grid: &mut TerrainGrid,
    fb: &mut PlayerFeedback,
    tx: usize,
    ty: usize,
    hit_pos: Vec2,
    dmg: i32,
) -> bool {
    if grid.raw(tx as i32, ty as i32) == 16 {
        let variant = crate::terrain::barrel_variant_at(grid, fb.level.as_deref(), tx, ty);
        grid.cells[ty][tx] = 0;
        if let Some(hp) = fb.terrain_hp.as_deref_mut()
            && ty < hp.height
            && tx < hp.width
        {
            hp.hp[ty][tx] = 0;
        }
        if let Some(d) = fb.dirty.as_deref_mut() {
            d.0 = true;
        }
        let (radius, fire) = match variant {
            2 => (64.0, false),
            1 => (48.0, true),
            _ => (48.0, false),
        };
        commands.spawn((
            BarrelExplosion {
                timer: 0.24,
                radius,
                damage: 25,
                fire,
            },
            Transform::from_xyz(tx as f32 * TILE, ty as f32 * TILE, 0.0),
        ));
        emit_vfx(
            &mut fb.vfx,
            VfxEvent::BarrelSparks {
                pos: Vec2::new(tx as f32 * TILE, ty as f32 * TILE),
            },
        );
        return true;
    }
    if let Some(hp) = fb.terrain_hp.as_deref_mut() {
        match damage_terrain_cell(grid, hp, tx, ty, dmg) {
            CellDamageResult::IgnitedBarrel => {
                if let Some(d) = fb.dirty.as_deref_mut() {
                    d.0 = true;
                }
                commands.spawn((
                    BarrelExplosion {
                        timer: 0.24,
                        radius: 48.0,
                        damage: 25,
                        fire: false,
                    },
                    Transform::from_xyz(tx as f32 * TILE, ty as f32 * TILE, 0.0),
                ));
                return true;
            }
            CellDamageResult::Destroyed(raw) => {
                if let Some(d) = fb.dirty.as_deref_mut() {
                    d.0 = true;
                }
                if let Some(bp) = fb.bridges.as_deref_mut() {
                    schedule_bridge_crumble(grid, bp, tx, ty, raw == 4);
                }
                if let Some(cp) = fb.collapses.as_deref_mut() {
                    schedule_collapse_above(grid, cp, tx, ty, raw, 0.55);
                }
                let wood = matches!(raw, 4 | 18);
                emit_sfx(
                    &mut fb.sfx,
                    if wood {
                        Sfx::TileBreakWood
                    } else if matches!(raw, 2 | 8 | 21) {
                        Sfx::TileBreakStone
                    } else {
                        Sfx::TileBreakDirt
                    },
                );
                emit_vfx(
                    &mut fb.vfx,
                    VfxEvent::TileChip {
                        pos: hit_pos,
                        wood,
                        count: 4,
                    },
                );
                return true;
            }
            CellDamageResult::Chipped(raw) => {
                emit_vfx(
                    &mut fb.vfx,
                    VfxEvent::TileChip {
                        pos: hit_pos,
                        wood: matches!(raw, 4 | 18),
                        count: 3,
                    },
                );
                return true;
            }
            CellDamageResult::None => {}
        }
    }
    false
}

/// `Blade.TryHitWalls` (`Blade.cs:109-132`): dual horizontal raycasts `19 px`
/// ahead at `y + 12.0` and `y + 17.0`.
fn try_hit_walls(
    commands: &mut Commands,
    grid: &mut TerrainGrid,
    fb: &mut PlayerFeedback,
    pos: Vec2,
    facing: f32,
    dmg: i32,
) -> bool {
    let dir = Vec2::new(facing.signum(), 0.0);
    for y_off in [12.0_f32, 17.0_f32] {
        let origin = Vec2::new(pos.x - facing.signum() * 2.0, pos.y + y_off);
        if let Some((hit, tx, ty)) = raycast_solid_terrain(grid, origin, dir, 19.0) {
            damage_cell_with_sword(commands, grid, fb, tx, ty, hit, dmg);
            return true;
        }
    }
    false
}

/// Spawn a short-lived invisible katana slash hitbox (`SwingSwordEnemies` / `SwingSwordGround`).
fn spawn_sword_hitbox(commands: &mut Commands, pos: Vec2, facing: f32, radius: f32, dmg: i32) {
    let sdef = bro_defs::ProjectileDef {
        class: "None",
        sprite: None,
        frame_w: 16.0,
        frame_h: 16.0,
        frames: 1,
        draw_w: radius * 2.0,
        draw_h: 22.0,
        damage: dmg,
        life: 0.065,
        size: radius,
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
    let hit_pos = pos + Vec2::new(facing.signum() * (radius * 0.75 + 4.0), 9.0);
    commands.spawn((
        Bullet {
            vel: Vec2::new(facing.signum() * 40.0, 0.0),
            life: sdef.life,
            anim_time: 0.0,
            def: sdef,
            pierce_left: 8,
            hit_cooldown: 0.0,
        },
        Sprite {
            color: Color::NONE,
            ..default()
        },
        Transform::from_xyz(hit_pos.x, hit_pos.y, Z_BULLET),
    ));
}

/// `Blade.UseFire` + `FireWeapon` (`Blade.cs:54-106`): 6-frame katana slash
/// with energy-gated bullet deflection, dual wall raycasts (`groundSwordDamage = 2`),
/// and `damage = 5` enemy slice.
pub(crate) fn start_katana_slash(
    commands: &mut Commands,
    player: &mut Player,
    grid: &mut TerrainGrid,
    fb: &mut PlayerFeedback,
    new_pos: Vec2,
) {
    player.gun_frame = 6;
    player.gun_counter = 0.0;
    let sign = player.facing.signum();

    if let Some(b) = fb.buffs.as_deref_mut() {
        b.deflect_timer = b.deflect_timer.max(b.brade_deflect_energy);
        b.brade_deflect_energy = 0.0;
        b.brade_hit_wall = false;
    }

    let hit_wall = try_hit_walls(commands, grid, fb, new_pos, sign, GROUND_SWORD_DAMAGE);
    if hit_wall {
        if let Some(b) = fb.buffs.as_deref_mut() {
            b.brade_hit_wall = true;
        }
        if let Some(sh) = fb.shake.as_deref_mut() {
            sh.add(0.15);
        }
        spawn_sword_hitbox(commands, new_pos, sign, 6.0, ENEMY_SWORD_DAMAGE);
    } else {
        spawn_sword_hitbox(commands, new_pos, sign, 13.0, ENEMY_SWORD_DAMAGE);
    }
    emit_sfx(&mut fb.sfx, Sfx::SwordSlash);
}

/// Recharge `deflectProjectilesEnergy` (`+0.5/s` up to `0.45 s`), tick dash
/// cooldown, and keep active slash frames (`gunFrame >= 3`) slicing (`Blade.RunGun`).
pub(crate) fn tick_katana_passive(
    commands: &mut Commands,
    player: &Player,
    grid: &mut TerrainGrid,
    fb: &mut PlayerFeedback,
    new_pos: Vec2,
    t: f32,
) {
    let Some(b) = fb.buffs.as_deref_mut() else {
        return;
    };
    b.brade_dash_cooldown = (b.brade_dash_cooldown - t).max(0.0);
    if b.brade_dash_timer <= 0.0 {
        b.brade_deflect_energy =
            (b.brade_deflect_energy + t * DEFLECT_RECHARGE_RATE).min(DEFLECT_MAX_ENERGY);
    }
    // During active katana follow-through frames `5..=3`, continue checking
    // for wall contact if not yet struck.
    if b.brade_dash_timer <= 0.0 && player.gun_frame >= 3 && !b.brade_hit_wall {
        let sign = player.facing.signum();
        if try_hit_walls(commands, grid, fb, new_pos, sign, GROUND_SWORD_DAMAGE) {
            if let Some(b) = fb.buffs.as_deref_mut() {
                b.brade_hit_wall = true;
            }
            if let Some(sh) = fb.shake.as_deref_mut() {
                sh.add(0.15);
            }
        }
    }
}

/// `Blade.UseSpecial` (`Blade.cs:316-346`): instant `0.50 s` invulnerable
/// horizontal katana dash (`240 px/s`, `0.55 s` cooldown, no throw delay!).
pub(crate) fn try_start_dash(player: &mut Player, fb: &mut PlayerFeedback, pos: Vec2) -> bool {
    let cooldown_ready = fb
        .buffs
        .as_deref()
        .is_none_or(|b| b.brade_dash_cooldown <= 0.0 && b.brade_dash_timer <= 0.0);
    if !cooldown_ready || player.special_ammo == 0 {
        return false;
    }
    player.special_ammo = player.special_ammo.saturating_sub(1);
    player.using_special = false;
    player.special_thrown = true;
    player.grounded = false;
    player.ducking = false;
    player.wall_dir = 0;
    if let Some(b) = fb.buffs.as_deref_mut() {
        b.brade_dash_timer = DASH_DURATION;
        b.brade_dash_cooldown = DASH_COOLDOWN;
        b.brade_dash_y = pos.y;
        b.brade_dash_tick = 0.0;
        b.brade_dash_frame = 0;
        b.brade_dash_frame_counter = 0.0;
        b.deflect_timer = b.deflect_timer.max(DASH_DURATION);
    }
    emit_sfx(&mut fb.sfx, Sfx::SwordSlash);
    true
}

/// `Blade.RunMovement` + `ChangeFrame` (`Blade.cs:195-272`): horizontal
/// `240 px/s` dash at locked altitude `Y`, invulnerability (`0.30 s` grace),
/// bullet deflection, `24 px` terrain carving (`damage = 3`), enemy slicing
/// (`damage = 5`), and fading afterimage ghosts!
#[allow(clippy::too_many_arguments)]
pub(crate) fn step_dash_movement(
    commands: &mut Commands,
    player: &mut Player,
    sprites: &PlayerSprites,
    grid: &mut TerrainGrid,
    fb: &mut PlayerFeedback,
    life: Option<&mut PlayerLife>,
    new_pos: &mut Vec2,
    t: f32,
) {
    let sign = player.facing.signum();
    player.wall_dir = 0;
    player.ducking = false;
    player.grounded = false;
    player.vel = Vec2::new(DASH_SPEED * sign, 0.0);
    if let Some(l) = life {
        l.invuln = l.invuln.max(0.30);
    }

    let (dash_y, do_tick, dash_frame, ended) = {
        let Some(b) = fb.buffs.as_deref_mut() else {
            return;
        };
        b.brade_dash_timer = (b.brade_dash_timer - t).max(0.0);
        b.deflect_timer = b.deflect_timer.max(0.10);
        b.brade_dash_frame_counter += t;
        while b.brade_dash_frame_counter >= DASH_FRAME_RATE {
            b.brade_dash_frame_counter -= DASH_FRAME_RATE;
            b.brade_dash_frame = b.brade_dash_frame.wrapping_add(1);
            if b.brade_dash_frame % 4 == 0 {
                emit_sfx(&mut fb.sfx, Sfx::SwordSlash);
            }
        }
        b.brade_dash_tick += t;
        let tick_now = if b.brade_dash_tick >= DASH_TICK_STEP {
            b.brade_dash_tick -= DASH_TICK_STEP;
            true
        } else {
            false
        };
        (
            b.brade_dash_y,
            tick_now,
            b.brade_dash_frame,
            b.brade_dash_timer <= 0.0,
        )
    };

    new_pos.y = dash_y;

    if do_tick {
        // Carve destructible terrain ahead (`MapController.DamageGround(3, 24f)`
        // at `(X + 16*dir, Y + 7)`) BEFORE moving so Brade slices straight through!
        let carve_center = Vec2::new(new_pos.x + sign * 16.0, new_pos.y + 7.0);
        let min_cx = ((carve_center.x - DASH_GROUND_RADIUS) / TILE).floor() as i32;
        let max_cx = ((carve_center.x + DASH_GROUND_RADIUS) / TILE).ceil() as i32;
        let min_cy = ((carve_center.y - DASH_GROUND_RADIUS) / TILE).floor() as i32;
        let max_cy = ((carve_center.y + DASH_GROUND_RADIUS) / TILE).ceil() as i32;
        for cy in min_cy..=max_cy {
            for cx in min_cx..=max_cx {
                if !grid.is_solid(cx, cy) {
                    continue;
                }
                let cell_pos = Vec2::new(cx as f32 * TILE, cy as f32 * TILE);
                if cell_pos.distance(carve_center) <= DASH_GROUND_RADIUS {
                    damage_cell_with_sword(
                        commands,
                        grid,
                        fb,
                        cx as usize,
                        cy as usize,
                        cell_pos,
                        DASH_GROUND_DAMAGE,
                    );
                }
            }
        }

        // Slice all enemies along the dash (`damage = 5`, penetrating, gibbing).
        spawn_sword_hitbox(commands, *new_pos, sign, 14.0, ENEMY_SWORD_DAMAGE);

        // `CreateFaderTrailInstance`: spawn translucent dash afterimage ghost!
        let col = 23 + (dash_frame % 2);
        commands.spawn((
            BradeAfterimage {
                timer: 0.16,
                max_time: 0.16,
            },
            Sprite {
                image: sprites.body.clone(),
                rect: Some(frame_rect(col, 0)),
                custom_size: Some(Vec2::splat(BODY_SIZE)),
                color: Color::srgba(0.75, 0.85, 1.0, 0.55),
                flip_x: sign < 0.0,
                ..default()
            },
            Transform::from_xyz(new_pos.x, new_pos.y + SPRITE_OFFSET_Y, Z_PLAYER - 0.5),
        ));
    }

    let (moved, _, _) = move_and_collide(
        grid,
        *new_pos,
        TERRAIN_HALF,
        Vec2::new(DASH_SPEED * sign * t, 0.0),
    );
    new_pos.x = moved.x;
    new_pos.y = dash_y;

    if ended {
        player.gun_frame = 0;
        player.action = Action::Air;
    }
}

/// Exact dash body frame (`bros/6_body.rgba` row 0, cols `23..=24`, red cape!).
pub(crate) fn dash_body_frame(b: &ActiveSpecialBuffs) -> (usize, usize) {
    (23 + (b.brade_dash_frame % 2), 0)
}

/// Exact dash spinning-katana gun frame (`bros/6_gun.rgba` row 0, cols `11..=18`).
pub(crate) fn dash_gun_frame(b: &ActiveSpecialBuffs) -> (usize, usize) {
    (11 + (b.brade_dash_frame % 8), 0)
}

/// `Blade.StartCustomMelee` (`Blade.cs:459-473`): begin `ThrowingKnife` melee
/// animation (or queue follow-up throw if pressed mid-throw).
pub(crate) fn start_throwing_knife_melee(b: &mut ActiveSpecialBuffs) {
    if !b.brade_knife_active || b.brade_knife_frame > 3 {
        b.brade_knife_active = true;
        b.brade_knife_frame = 0;
        b.brade_knife_counter = -0.05;
        b.brade_knife_thrown = false;
        b.brade_knife_followup = false;
    } else {
        b.brade_knife_followup = true;
    }
}

/// `Blade.AnimateCustomMelee` + `ThrowKnife` (`Blade.cs:475-524`):
/// plays `row 6 cols 25..=31` at `0.025 s`/frame, releases `ThrowingKnife`
/// (`special/6.rgba`, `vx = player.vel.x + 250 * dir`, `damage = 3`) on frame 3!
pub(crate) fn tick_throwing_knife_melee(
    commands: &mut Commands,
    player: &Player,
    sprites: &PlayerSprites,
    fb: &mut PlayerFeedback,
    new_pos: Vec2,
    t: f32,
) {
    let Some(b) = fb.buffs.as_deref_mut() else {
        return;
    };
    if !b.brade_knife_active {
        return;
    }
    b.brade_knife_counter += t;
    let mut should_throw = false;
    while b.brade_knife_counter >= 0.025 {
        b.brade_knife_counter -= 0.025;
        b.brade_knife_frame += 1;
        if b.brade_knife_frame == 1 {
            b.brade_knife_counter -= 0.0334;
        }
        if b.brade_knife_frame == 3 && !b.brade_knife_thrown {
            b.brade_knife_thrown = true;
            should_throw = true;
        }
        if b.brade_knife_frame >= 6 {
            if b.brade_knife_followup {
                b.brade_knife_followup = false;
                b.brade_knife_frame = 1;
                b.brade_knife_counter -= 0.08;
                b.brade_knife_thrown = false;
            } else {
                b.brade_knife_active = false;
                b.brade_knife_frame = 0;
                break;
            }
        }
    }

    if should_throw {
        let sign = player.facing.signum();
        let origin = new_pos + Vec2::new(sign * 16.0, 10.0);
        let vx = player.vel.x + THROWING_KNIFE_SPEED * sign;
        let kdef = bro_defs::ProjectileDef {
            class: "ThrowingKnife",
            sprite: Some("special/6.rgba"),
            frame_w: 16.0,
            frame_h: 16.0,
            frames: 1,
            draw_w: 16.0,
            draw_h: 16.0,
            damage: THROWING_KNIFE_DAMAGE,
            life: THROWING_KNIFE_LIFE,
            size: 8.0,
            affect_scenery: true,
            wide: false,
            horizontal: true,
            explode_range: 0.0,
            gravity: 0.0,
            bounce_x: 0.0,
            bounce_y: 0.0,
            friction: 0.0,
            max_penetrations: 1,
        };
        let img = sprites
            .special
            .clone()
            .or_else(|| sprites.projectile.clone())
            .unwrap_or_default();
        commands.spawn((
            Bullet {
                vel: Vec2::new(vx, 0.0),
                life: kdef.life,
                anim_time: 0.0,
                def: kdef,
                pierce_left: 1,
                hit_cooldown: 0.0,
            },
            Sprite {
                image: img,
                rect: Some(Rect::new(0.0, 0.0, 16.0, 16.0)),
                custom_size: Some(Vec2::splat(16.0)),
                flip_x: sign < 0.0,
                ..default()
            },
            Transform::from_xyz(origin.x, origin.y, Z_BULLET),
        ));
        emit_sfx(&mut fb.sfx, Sfx::Melee);
    }
}

/// Exact throwing-knife melee body frame (`bros/6_body.rgba` row 6, cols `25..=31`).
pub(crate) fn throwing_knife_body_frame(b: &ActiveSpecialBuffs) -> (usize, usize) {
    (25 + b.brade_knife_frame.clamp(0, 6) as usize, 6)
}

/// Fade out and despawn Brade dash afterimages.
pub(crate) fn update_afterimages<F: bevy::ecs::query::QueryFilter>(
    commands: &mut Commands,
    q: &mut Query<(Entity, &mut BradeAfterimage, &mut Sprite), F>,
    dt: f32,
) {
    for (e, mut ghost, mut sp) in q.iter_mut() {
        ghost.timer -= dt;
        if ghost.timer <= 0.0 {
            commands.entity(e).try_despawn();
        } else {
            let alpha = (ghost.timer / ghost.max_time).clamp(0.0, 1.0) * 0.55;
            sp.color = Color::srgba(0.75, 0.85, 1.0, alpha);
        }
    }
}
