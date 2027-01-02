//! Call-in tank spawning, tank shell/cannon projectiles, and crush damage helper.

use bevy::prelude::*;

use crate::assets::PlayerSprites;
use crate::assets::bro_defs::ProjectileDef;
use crate::audio::{Sfx, emit_sfx};
use crate::beheading::Victim;
use crate::coop::PlayerSlot;
use crate::doodads::{DoodadSprites, Mook, MookExtra, spawn_mook_corpse};
use crate::parallax::{TILE, VIEW_HALF_WIDTH};
use crate::player::bros::burt_brommer::WallPierce;
use crate::player::bros::tank_bro::{BazookaBlast, EXTRA_TANK, EXTRA_TURRET};
use crate::player::{Bullet, Player, Z_BULLET};
use crate::terrain::TerrainGrid;
use crate::vfx::{VfxEvent, emit_vfx};

use super::{
    BoostPhase, CANNON_CRUSH_CELLS, CANNON_DAMAGE, CANNON_FIRE_SPEED, CANNON_LIFE, CANNON_RANGE,
    SHELL_DAMAGE, SHELL_GRAVITY, SHELL_LIFE, SHELL_RANGE, SHELL_SPEED_X, SHELL_SPEED_Y,
    TANK_CELL_SIZE, TANK_HALF, TANK_OFFSET_Y, TANK_SPEED, TankBroTank, TankShell, TankTurret,
    Z_TANK, Z_TURRET_LOCAL, cell_rect,
};

/// Scans the 5 snapped `16 px` columns around `beacon` for the lowest pair of
/// neighbouring columns of equal surface height and spawns `TankBroTank` +
/// child `TankTurret` (`GrenadeAirstrike.SpawnTank`, `GrenadeAirstrike.cs:65-125`).
pub(crate) fn spawn_call_in_tank(
    commands: &mut Commands,
    grid: &TerrainGrid,
    beacon: Vec2,
    facing: f32,
    (owner, sprites): (PlayerSlot, Option<&PlayerSprites>),
) -> Entity {
    let world = grid.world_size();
    let screen_max_y = (beacon.y + 128.0).min(world.y);
    let center_col = (beacon.x / TILE).round() as i32;
    let max_col = (grid.width as i32 - 1).max(0);
    let top_row = grid.height as i32 - 1;

    let mut cols: [(f32, Option<f32>); 5] = [(0.0, None); 5];
    for (idx, offset) in (-2..=2).enumerate() {
        let col = (center_col + offset).clamp(0, max_col);
        let mut surface = None;
        for row in (0..=top_row).rev() {
            if grid.is_solid(col, row) {
                surface = Some(row as f32 * TILE + TILE * 0.5);
                break;
            }
        }
        cols[idx] = (col as f32 * TILE, surface);
    }

    let mut best_y = cols[2].1.unwrap_or(beacon.y);
    let mut best_x = cols[2].0;
    for j in 0..4 {
        if let (Some(y0), Some(y1)) = (cols[j].1, cols[j + 1].1)
            && (y0 - y1).abs() < 0.5
            && y0 <= best_y
        {
            best_y = y0;
            best_x = cols[j].0;
        }
    }

    let mut spawn_x = (best_x + 8.0).clamp(TANK_HALF.x, (world.x - TANK_HALF.x).max(TANK_HALF.x));
    let mut spawn_y = screen_max_y + 200.0;
    let mut tank_facing = if facing < 0.0 { -1.0 } else { 1.0 };
    let mut dash_on_start = false;

    if best_y > screen_max_y - TILE {
        spawn_x = (beacon.x - VIEW_HALF_WIDTH).max(0.0);
        spawn_y = beacon.y + 48.0;
        tank_facing = 1.0;
        dash_on_start = true;
    }

    let body_img = sprites
        .and_then(|s| s.extra.get(EXTRA_TANK).cloned())
        .unwrap_or_default();
    let turret_img = sprites
        .and_then(|s| s.extra.get(EXTRA_TURRET).cloned())
        .unwrap_or_default();

    let mut tank = TankBroTank {
        facing: tank_facing,
        ..Default::default()
    };
    if dash_on_start {
        tank.boost = BoostPhase::Boost;
        tank.boost_dir = 1.0;
        tank.fuel = 0.25;
        tank.cur_speed = TANK_SPEED * 2.0;
        tank.vel = Vec2::new(tank.cur_speed, 90.0);
    }

    commands
        .spawn((
            tank,
            owner,
            Sprite {
                image: body_img,
                rect: Some(cell_rect(0, 0)),
                custom_size: Some(Vec2::splat(TANK_CELL_SIZE)),
                flip_x: tank_facing < 0.0,
                ..default()
            },
            Transform::from_xyz(spawn_x, spawn_y + TANK_OFFSET_Y, Z_TANK),
        ))
        .with_children(|parent| {
            parent.spawn((
                TankTurret::default(),
                Sprite {
                    image: turret_img,
                    rect: Some(cell_rect(0, 0)),
                    custom_size: Some(Vec2::splat(TANK_CELL_SIZE)),
                    flip_x: tank_facing < 0.0,
                    ..default()
                },
                Transform::from_xyz(0.0, 0.0, Z_TURRET_LOCAL),
            ));
        })
        .id()
}

pub(super) fn spawn_tank_shell(
    commands: &mut Commands,
    pos: Vec2,
    dir: f32,
    sprites: Option<&PlayerSprites>,
    sfx: &mut Option<ResMut<Messages<Sfx>>>,
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
) {
    let pdef = ProjectileDef {
        class: "HeavyShell",
        sprite: None,
        frame_w: 16.0,
        frame_h: 16.0,
        frames: 1,
        draw_w: 16.0,
        draw_h: 16.0,
        damage: SHELL_DAMAGE,
        life: SHELL_LIFE,
        size: 8.0,
        affect_scenery: true,
        wide: false,
        horizontal: false,
        explode_range: SHELL_RANGE,
        gravity: SHELL_GRAVITY,
        bounce_x: 0.0,
        bounce_y: 0.0,
        friction: 0.0,
        max_penetrations: 0,
    };
    let img = sprites.map(|s| s.grenade.clone()).unwrap_or_default();
    commands.spawn((
        Bullet {
            vel: Vec2::new(SHELL_SPEED_X * dir, SHELL_SPEED_Y),
            life: pdef.life,
            anim_time: 0.0,
            def: pdef,
            pierce_left: 1,
            hit_cooldown: 0.0,
        },
        TankShell,
        Sprite {
            image: img,
            rect: Some(Rect::new(0.0, 0.0, 16.0, 16.0)),
            custom_size: Some(Vec2::splat(16.0)),
            flip_x: dir < 0.0,
            ..default()
        },
        Transform::from_xyz(pos.x, pos.y, Z_BULLET),
    ));
    emit_sfx(sfx, Sfx::TankCannon);
    emit_vfx(vfx, VfxEvent::MuzzleFlash { pos, facing: dir });
}

pub(super) fn spawn_tank_cannon(
    commands: &mut Commands,
    pos: Vec2,
    dir: f32,
    sprites: Option<&PlayerSprites>,
    sfx: &mut Option<ResMut<Messages<Sfx>>>,
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
) {
    let pdef = ProjectileDef {
        class: "RocketMassive",
        sprite: Some("proj/33.rgba"),
        frame_w: 16.0,
        frame_h: 16.0,
        frames: 4,
        draw_w: 32.0,
        draw_h: 16.0,
        damage: CANNON_DAMAGE,
        life: CANNON_LIFE,
        size: 12.0,
        affect_scenery: true,
        wide: false,
        horizontal: true,
        explode_range: CANNON_RANGE,
        gravity: 0.0,
        bounce_x: 0.0,
        bounce_y: 0.0,
        friction: 0.0,
        max_penetrations: 0,
    };
    let img = sprites
        .and_then(|s| s.projectile.clone())
        .unwrap_or_default();
    commands.spawn((
        Bullet {
            vel: Vec2::new(CANNON_FIRE_SPEED * dir, 0.0),
            life: pdef.life,
            anim_time: 0.0,
            def: pdef,
            pierce_left: 1,
            hit_cooldown: 0.0,
        },
        WallPierce {
            left: CANNON_CRUSH_CELLS,
            last_cell: None,
        },
        Sprite {
            image: img,
            rect: Some(Rect::new(0.0, 0.0, 16.0, 16.0)),
            custom_size: Some(Vec2::new(32.0, 16.0)),
            flip_x: dir > 0.0, // `rocket_TankBro` faces left in the source sheet.
            ..default()
        },
        Transform::from_xyz(pos.x, pos.y, Z_BULLET),
    ));
    emit_sfx(sfx, Sfx::TankCannon);
    emit_vfx(vfx, VfxEvent::MuzzleFlash { pos, facing: dir });
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn damage_mooks_in_rect(
    commands: &mut Commands,
    mooks: &mut Query<
        (Entity, &mut Mook, &Transform, Option<&mut MookExtra>),
        (
            Without<TankBroTank>,
            Without<TankTurret>,
            Without<Player>,
            Without<BazookaBlast>,
        ),
    >,
    doodad_sprites: Option<&DoodadSprites>,
    sfx: &mut Option<ResMut<Messages<Sfx>>>,
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
    center: Vec2,
    half: Vec2,
    damage: i32,
    force: Vec2,
    mut hit_list: Option<&mut Vec<Entity>>,
) -> bool {
    let mut hit_any = false;
    for (me, mut mook, mtf, mut extra) in mooks.iter_mut() {
        if !mook.alive {
            continue;
        }
        if hit_list.as_deref().is_some_and(|hl| hl.contains(&me)) {
            continue;
        }
        let mcenter = mtf.translation.truncate() - Vec2::new(0.0, 2.0);
        if (mcenter.x - center.x).abs() > half.x + 9.0
            || (mcenter.y - center.y).abs() > half.y + 11.0
        {
            continue;
        }
        hit_any = true;
        if let Some(hl) = hit_list.as_deref_mut() {
            hl.push(me);
        }
        let mpos = mtf.translation.truncate();
        let mut survived = false;
        let health_left = extra.as_deref().map_or(1, |e| e.hp) - damage;
        if let Some(ex) = extra.as_deref_mut()
            && ex.hp > 1
        {
            ex.hp -= damage;
            survived = ex.hp > 0;
        }
        if survived {
            emit_sfx(sfx, Sfx::GibSplat);
        } else {
            mook.alive = false;
            if let Some(para) = extra.as_deref_mut().and_then(|e| e.parachute.take()) {
                commands.entity(para).try_despawn();
            }
            let who = Victim::of(extra.as_deref());
            let dir = if mcenter.x >= center.x { 1.0 } else { -1.0 };
            let impulse = Vec2::new(
                if force.x.abs() > 1.0 {
                    force.x
                } else {
                    dir * 100.0
                },
                force.y,
            );
            spawn_mook_corpse(
                commands,
                doodad_sprites,
                mpos,
                impulse,
                mook.facing,
                who,
                Some(health_left),
            );
            commands.entity(me).try_despawn();
            commands.entity(mook.gun).try_despawn();
            let kind = who.kind;
            emit_sfx(sfx, kind.voice(Sfx::MookDeath));
            emit_sfx(sfx, Sfx::GibSplat);
            let feet = mpos - Vec2::new(0.0, kind.frame_dims().2);
            crate::gore::bleed(vfx, kind, feet, impulse);
        }
    }
    hit_any
}
