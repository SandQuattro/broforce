//! **Tank Bro's Pilotable Tank (`TankBroTank.cs` + `TankBroTankTurret.cs` +
//! `GrenadeAirstrike.SpawnTank`)** — call-in landing search, piloting enter /
//! leave, driving & jumping, 3-charge boost wind-up/ram, driving & boosting
//! unit/terrain crush, dual-weapon turret (`TankShell` + `RocketMassive`),
//! tank damage/destruction, and `BazookaBlast` stepper.
//!
//! Sources:
//! - `GrenadeAirstrike.cs:65-125` (`SpawnTank`: 16 px snap, 5-column equal-pair
//!   lowest spot, `screenMaxY + 200` drop or side entry at `Y + 48` when blocked)
//! - `TankBroTank.cs:52-748` + `TankBroTank.prefab` (`48×48`, `offset.y = 20`,
//!   `health = 150`, `maxDamageBeforeExploding = 25`, `speed = 60`,
//!   `_jumpForce = 290`, `maxFallSpeed = -600`, `originalSpecialAmmo = 3`)
//! - `TankBroTankTurret.cs:57-360` + `TankBroTankTurret.prefab` (`48×48`,
//!   `cannonFireSpeed = 44`, Shell `(135*dir, 135)` at FL6 from `(X+17*dir, Y+33)`,
//!   Cannon `44*dir` at FL7 from `(X+24*dir, Y+22)`, switch frames `0..=20`)
//! - `HeavyShell.prefab` (`life = 6`, `damage = 10`, `range = 36`, gravity `600`)
//! - `RocketMassive.prefab` (`life = 1`, `damage = 15`, `range = 56`,
//!   `horizontalAcceleration = 120`, `crushWallLayers = 3`)

use bevy::prelude::*;

use crate::assets::PlayerSprites;
use crate::assets::bro_defs::ProjectileDef;
use crate::audio::{Sfx, emit_sfx};
use crate::beheading::Victim;
use crate::doodads::{DoodadSprites, Mook, MookExtra, MookKind, spawn_mook_corpse};
use crate::parallax::{TILE, VIEW_HALF_WIDTH};
use crate::terrain::{TerrainGrid, move_and_collide, standing_on_solid};
use crate::vfx::{VfxEvent, emit_vfx};

use super::super::movement::apply_ground_friction;
use super::super::parachute::{Parachute, knock_hero};
use super::super::specials::{BOMBER_BLAST, Explosion, UnitBlast};
use super::super::{
    BroEntityEnv, Bullet, GRAVITY, GunVisual, MAX_DT, Player, PlayerLife, SPRITE_OFFSET_Y,
    Z_BULLET, Z_PLAYER,
};
use super::bronan::SmashState;
use super::burt_brommer::WallPierce;
use super::ground_wave::{WaveKind, spawn_ground_wave};
use super::tank_bro::{
    BLAST_DAMAGE, BLAST_FORCE, BLAST_GROUND_DAMAGE, BLAST_GROW_STEP, BLAST_MAX_SIZE,
    BLAST_MIN_SIZE, BLAST_RATE, BazookaBlast, EXTRA_TANK, EXTRA_TURRET, TankInput,
};
use super::{damage_ground_range, spawn_strike};

pub(crate) const TANK_CELL_SIZE: f32 = 48.0;
pub(crate) const TANK_OFFSET_Y: f32 = 20.0;
pub(crate) const Z_TANK: f32 = Z_PLAYER - 0.3;
pub(crate) const Z_TURRET_LOCAL: f32 = 0.15;

const TANK_HALF: Vec2 = Vec2::new(11.0, 14.0);
const TANK_HEALTH: i32 = 150;
const TANK_HURT_THRESHOLD: i32 = 25;
const TANK_CRUSH_EJECT_THRESHOLD: i32 = 50;
const TANK_SPEED: f32 = 60.0;
const TANK_JUMP_FORCE: f32 = 290.0;
const TANK_MAX_FALL: f32 = -600.0;
const TANK_BOOST_CHARGES: u8 = 3;
const TANK_RUN_FRAME_RATE: f32 = 0.0334;
const TANK_TURRET_FRAME_RATE: f32 = 0.0334;
const TANK_PILOT_LEAVE_DELAY: f32 = 0.2;
const TANK_DASH_TAP_WINDOW: f32 = 0.28;
const BOOST_WINDUP_RATES: [f32; 5] = [0.0334, 0.0667, 0.133, 0.133, 0.25];
const BOOST_WINDUP_TURRET_OFF: [Vec2; 5] = [
    Vec2::new(0.0, 1.0),
    Vec2::new(0.0, 2.0),
    Vec2::new(-1.0, 3.0),
    Vec2::new(-2.0, 4.0),
    Vec2::new(-3.0, 5.0),
];

const SHELL_SPEED_X: f32 = 135.0;
const SHELL_SPEED_Y: f32 = 135.0;
const SHELL_LIFE: f32 = 6.0;
const SHELL_DAMAGE: i32 = 10;
const SHELL_RANGE: f32 = 36.0;
const SHELL_GRAVITY: f32 = 600.0;

pub(crate) const CANNON_FIRE_SPEED: f32 = 44.0;
pub(crate) const CANNON_ACCEL: f32 = 120.0;
const CANNON_LIFE: f32 = 1.0;
const CANNON_DAMAGE: i32 = 15;
const CANNON_RANGE: f32 = 56.0;
const CANNON_CRUSH_CELLS: i32 = 3;

/// Active turret weapon mode (`TankBroTankTurret.currentGunIndex`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TankGun {
    #[default]
    Shell,
    Cannon,
}

/// Tank boost state machine (`TankBroTank.cs:67-89, 277-325, 422-485`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BoostPhase {
    #[default]
    None,
    WindUp,
    Boost,
}

/// Pilotable tank entity summoned by Tank Bro's beacon (`TankBroTank.cs`).
#[derive(Component, Debug, Clone)]
pub struct TankBroTank {
    pub vel: Vec2,
    pub facing: f32,
    pub hp: i32,
    pub shield_damage: i32,
    pub boost: BoostPhase,
    pub boost_hold: f32,
    pub fuel: f32,
    pub charges: u8,
    pub frame: i32,
    pub counter: f32,
    pub grounded: bool,
    pub(crate) facing_time: f32,
    pub(crate) boost_dir: f32,
    pub(crate) cur_speed: f32,
    pub(crate) lifting_off: bool,
    pub(crate) lift_frames: i32,
    pub(crate) landing: bool,
    pub(crate) land_frames: i32,
    pub(crate) bob_frame: i32,
    pub(crate) hatch_open: bool,
    pub(crate) was_move_dir: i8,
    pub(crate) tap_dir: i8,
    pub(crate) tap_timer: f32,
}

impl Default for TankBroTank {
    fn default() -> Self {
        Self {
            vel: Vec2::ZERO,
            facing: 1.0,
            hp: TANK_HEALTH,
            shield_damage: 0,
            boost: BoostPhase::None,
            boost_hold: 0.0,
            fuel: 0.0,
            charges: TANK_BOOST_CHARGES,
            frame: 0,
            counter: 0.0,
            grounded: false,
            facing_time: 0.5,
            boost_dir: 1.0,
            cur_speed: TANK_SPEED,
            lifting_off: false,
            lift_frames: 0,
            landing: false,
            land_frames: 0,
            bob_frame: 0,
            hatch_open: false,
            was_move_dir: 0,
            tap_dir: 0,
            tap_timer: 0.0,
        }
    }
}

/// Child turret sprite & dual-weapon state machine (`TankBroTankTurret.cs`).
#[derive(Component, Debug, Clone, Default)]
pub struct TankTurret {
    pub gun: TankGun,
    pub frame: i32,
    pub counter: f32,
    pub firing: bool,
    pub queued: bool,
    pub switching: bool,
}

/// Marker component on the tank's lobbed `HeavyShell` projectile (`BroShotQuery`).
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct TankShell;

fn cell_rect(col: usize, row: usize) -> Rect {
    Rect::new(
        col as f32 * TANK_CELL_SIZE,
        row as f32 * TANK_CELL_SIZE,
        (col + 1) as f32 * TANK_CELL_SIZE,
        (row + 1) as f32 * TANK_CELL_SIZE,
    )
}

/// Applies damage to a [`TankBroTank`] (`TankBroTank.Damage`, `:108-131`).
/// Immune while boosting; returns `true` when the tank is destroyed.
pub(crate) fn damage_tank(
    tank: &mut TankBroTank,
    damage: i32,
    is_crush: bool,
    is_piloted: bool,
) -> bool {
    if tank.boost == BoostPhase::Boost || damage <= 0 {
        return false;
    }
    tank.shield_damage += damage;
    if is_crush && tank.shield_damage > TANK_CRUSH_EJECT_THRESHOLD && is_piloted {
        tank.hp = 0;
        return true;
    }
    tank.hp = (tank.hp - damage).max(0);
    tank.hp <= 0
}

/// Scans the 5 snapped `16 px` columns around `beacon` for the lowest pair of
/// neighbouring columns of equal surface height and spawns `TankBroTank` +
/// child `TankTurret` (`GrenadeAirstrike.SpawnTank`, `GrenadeAirstrike.cs:65-125`).
pub(crate) fn spawn_call_in_tank(
    commands: &mut Commands,
    grid: &TerrainGrid,
    beacon: Vec2,
    facing: f32,
    sprites: Option<&PlayerSprites>,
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

fn spawn_tank_shell(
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

fn spawn_tank_cannon(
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
fn damage_mooks_in_rect(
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
    booms: &mut Option<ResMut<Messages<Explosion>>>,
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
        let mut is_suicide = false;
        let health_left = extra.as_deref().map_or(1, |e| e.hp) - damage;
        if let Some(ex) = extra.as_deref_mut() {
            is_suicide = ex.kind == MookKind::Suicide;
            if ex.hp > 1 {
                ex.hp -= damage;
                if ex.hp > 0 {
                    survived = true;
                }
            }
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
            if is_suicide {
                if let Some(bm) = booms.as_deref_mut() {
                    bm.write(Explosion {
                        pos: mpos - Vec2::Y * MookKind::Suicide.frame_dims().2,
                        radius: 40.0,
                        damage: crate::doodads::SUICIDE_DAMAGE,
                        units: BOMBER_BLAST,
                    });
                }
            } else {
                spawn_mook_corpse(
                    commands,
                    doodad_sprites,
                    mpos,
                    impulse,
                    mook.facing,
                    who,
                    Some(health_left),
                );
            }
            commands.entity(me).try_despawn();
            commands.entity(mook.gun).try_despawn();
            let kind = who.kind;
            emit_sfx(sfx, kind.voice(Sfx::MookDeath));
            emit_sfx(sfx, Sfx::GibSplat);
            let feet = mpos - Vec2::new(0.0, kind.frame_dims().2);
            if is_suicide {
                crate::gore::blow_apart(vfx, who, feet);
            } else {
                crate::gore::bleed(vfx, kind, feet, impulse);
            }
        }
    }
    hit_any
}

/// Dedicated per-frame system for Tank Bro's [`BazookaBlast`] shockwaves and
/// pilotable [`TankBroTank`] + [`TankTurret`] entities.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_tankbro_tank(
    mut commands: Commands,
    time: Res<Time>,
    mut grid: ResMut<TerrainGrid>,
    mut env: BroEntityEnv,
    doodad_sprites: Option<Res<DoodadSprites>>,
    mut set: ParamSet<(
        Query<
            (
                Entity,
                &mut TankBroTank,
                &mut Transform,
                &mut Sprite,
                &Children,
            ),
            (
                Without<TankTurret>,
                Without<Player>,
                Without<GunVisual>,
                Without<Mook>,
                Without<BazookaBlast>,
            ),
        >,
        Query<
            (&mut TankTurret, &mut Transform, &mut Sprite),
            (
                Without<TankBroTank>,
                Without<Player>,
                Without<GunVisual>,
                Without<Mook>,
                Without<BazookaBlast>,
            ),
        >,
        Query<
            (
                &mut Player,
                &mut Transform,
                &mut Sprite,
                Option<&mut Visibility>,
                Option<&mut PlayerLife>,
                &mut Parachute,
            ),
            (
                Without<TankBroTank>,
                Without<TankTurret>,
                Without<GunVisual>,
                Without<Mook>,
                Without<BazookaBlast>,
            ),
        >,
        Query<
            &mut Visibility,
            (
                With<GunVisual>,
                Without<Player>,
                Without<TankBroTank>,
                Without<TankTurret>,
            ),
        >,
        Query<
            (Entity, &mut BazookaBlast, &Transform),
            (
                Without<TankBroTank>,
                Without<TankTurret>,
                Without<Player>,
                Without<Mook>,
            ),
        >,
        Query<
            (Entity, &mut Mook, &Transform, Option<&mut MookExtra>),
            (
                Without<TankBroTank>,
                Without<TankTurret>,
                Without<Player>,
                Without<BazookaBlast>,
            ),
        >,
    )>,
) {
    if env.paused() {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, MAX_DT);

    // Always despawn Tank Bro's tanks when another bro is active (note: tank
    // stays alive when Tank Bro dies while still the active bro!).
    if !env.owner_is(33) {
        let tank_entities: Vec<Entity> = set.p0().iter().map(|(e, ..)| e).collect();
        for te in tank_entities {
            commands.entity(te).try_despawn();
        }
        let blast_entities: Vec<Entity> = set.p4().iter().map(|(e, ..)| e).collect();
        for be in blast_entities {
            commands.entity(be).try_despawn();
        }
        if let Some(b) = env.fb.buffs.as_deref_mut()
            && b.tank_bro.piloting.is_some()
        {
            b.tank_bro.piloting = None;
            b.tank_bro.pilot_time = 0.0;
            b.tank_bro.drive = TankInput::default();
            b.tank_bro.eject = None;
            if let Ok((_, _, mut body, vis, ..)) = set.p2().single_mut() {
                if let Some(mut v) = vis {
                    *v = Visibility::Inherited;
                }
                if body.color == Color::NONE {
                    body.color = Color::WHITE;
                }
            }
            for mut gv in &mut set.p3() {
                *gv = Visibility::Inherited;
            }
        }
        return;
    }

    // 1) Step all expanding BazookaBlast shockwaves.
    {
        let mut blasts_data: Vec<(Entity, Vec2)> = Vec::new();
        for (be, _, tf) in &set.p4() {
            blasts_data.push((be, tf.translation.truncate()));
        }
        if !blasts_data.is_empty() {
            // Collect blast updates without overlapping ParamSet borrows:
            // step ticks and gather pending blast areas first.
            let mut active_blasts: Vec<(Entity, Vec2, f32, Vec<Entity>, bool)> = Vec::new();
            for (be, mut blast, btf) in &mut set.p4() {
                let pos = btf.translation.truncate();
                let mut do_step = false;
                let mut finish = false;
                if blast.tick < 0.0 {
                    blast.tick = 0.0;
                    do_step = true;
                } else {
                    blast.tick += dt;
                    if blast.tick >= BLAST_RATE {
                        blast.tick -= BLAST_RATE;
                        blast.size += BLAST_GROW_STEP;
                        do_step = true;
                        if blast.size >= BLAST_MAX_SIZE {
                            finish = true;
                        }
                    }
                }
                if do_step {
                    active_blasts.push((
                        be,
                        pos,
                        blast.size,
                        std::mem::take(&mut blast.hit),
                        finish,
                    ));
                }
            }
            for (be, pos, size, mut hit_list, finish) in active_blasts {
                let half = Vec2::new(size, size * 0.55);
                damage_ground_range(&mut grid, &mut env.fb, pos, size, BLAST_GROUND_DAMAGE);
                let is_piloting =
                    (env.fb.buffs.as_deref()).is_some_and(|b| b.tank_bro.piloting.is_some());
                if let Ok((mut hero, tf, .., mut life, mut chute)) = set.p2().single_mut()
                    && !is_piloting
                    && !life.as_deref().is_some_and(|l| l.dead || l.invuln > 0.0)
                {
                    let feet = tf.translation.truncate() - Vec2::Y * SPRITE_OFFSET_Y;
                    // Nobody has fired the first one yet: both `ExplodeUnits` throw him.
                    let times = if size == BLAST_MIN_SIZE { 2.0 } else { 1.0 };
                    let reach = size.min(50.0);
                    let blast = UnitBlast::new(reach, reach, BLAST_FORCE.x, BLAST_FORCE.y);
                    if let Some(force) = blast.force_on_hero(pos, feet) {
                        let (fb, life) = (&mut env.fb, life.as_deref_mut());
                        let (bro, buffs) = (env.active_bro.as_deref(), fb.buffs.as_deref_mut());
                        knock_hero(&mut hero, &mut chute, bro, buffs, life, force * times);
                    }
                }
                {
                    let mut mq = set.p5();
                    damage_mooks_in_rect(
                        &mut commands,
                        &mut mq,
                        doodad_sprites.as_deref(),
                        &mut env.fb.sfx,
                        &mut env.fb.vfx,
                        &mut env.fb.booms,
                        pos,
                        half,
                        BLAST_DAMAGE,
                        BLAST_FORCE,
                        Some(&mut hit_list),
                    );
                }
                spawn_strike(
                    &mut commands,
                    "bazooka_blast",
                    pos,
                    half,
                    BLAST_DAMAGE,
                    16,
                    BLAST_FORCE,
                );
                emit_vfx(
                    &mut env.fb.vfx,
                    VfxEvent::ExplosionRangePop { pos, radius: size },
                );
                if finish {
                    emit_sfx(&mut env.fb.sfx, Sfx::Explosion);
                    let strength = 1.0;
                    emit_vfx(&mut env.fb.vfx, VfxEvent::HotFlash { pos, strength });
                    emit_vfx(
                        &mut env.fb.vfx,
                        VfxEvent::Explosion {
                            pos,
                            radius: BLAST_MAX_SIZE,
                        },
                    );
                    emit_vfx(
                        &mut env.fb.vfx,
                        VfxEvent::Plumes {
                            pos,
                            count: 5,
                            speed: 240.0,
                        },
                    );
                    commands.entity(be).try_despawn();
                } else if let Ok((_, mut blast, _)) = set.p4().get_mut(be) {
                    blast.hit = hit_list;
                }
            }
        }
    }

    // 2) Snapshot hero state (feet, alive) & TankBroState.
    let hero_info: Option<(Vec2, bool)> = set.p2().single().ok().map(|(_, tf, _, _, life, _)| {
        (
            tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y),
            life.is_none_or(|l| !l.dead),
        )
    });
    let real_melee_pressed = env.input.as_deref().is_some_and(|i| i.melee_just_pressed);

    let (mut piloting, pilot_time, drive, mut pending_eject) = env
        .fb
        .buffs
        .as_deref_mut()
        .map(|b| {
            (
                b.tank_bro.piloting,
                b.tank_bro.pilot_time,
                b.tank_bro.drive,
                b.tank_bro.eject.take(),
            )
        })
        .unwrap_or((None, 0.0, TankInput::default(), None));

    // If the hero died, drop piloting without harming the tank.
    if hero_info.is_some_and(|(_, alive)| !alive) {
        piloting = None;
        pending_eject = None;
    }

    // 3) Check entering a nearby pilotless tank on Melee press.
    let mut just_entered = false;
    if piloting.is_none()
        && real_melee_pressed
        && let Some((hero_feet, true)) = hero_info
    {
        let hero_center = hero_feet + Vec2::new(0.0, SPRITE_OFFSET_Y);
        let mut candidate: Option<(Entity, Vec2, f32)> = None;
        for (te, tank, tf, _, _) in &set.p0() {
            if tank.hp <= 0 {
                continue;
            }
            let tank_feet = tf.translation.truncate() - Vec2::new(0.0, TANK_OFFSET_Y);
            let switch_pos = tank_feet + Vec2::new(0.0, 28.0);
            let dx = (hero_feet.x - switch_pos.x).abs();
            let dy_center = (hero_center.y - switch_pos.y).abs();
            let dy_feet = (hero_feet.y - switch_pos.y).abs();
            if dx <= 20.0 && (dy_center <= 20.0 || dy_feet <= 20.0) {
                candidate = Some((te, tank_feet, tank.facing));
                break;
            }
        }
        if let Some((te, tank_feet, tank_facing)) = candidate {
            piloting = Some(te);
            just_entered = true;
            if let Some(b) = env.fb.buffs.as_deref_mut() {
                b.ride = None;
                b.tank_bro.piloting = Some(te);
                b.tank_bro.pilot_time = 0.0;
                b.tank_bro.smash = SmashState::default();
            }
            if let Ok((mut player, mut ptf, mut body, vis, ..)) = set.p2().single_mut() {
                player.vel = Vec2::ZERO;
                player.facing = tank_facing;
                player.grounded = true;
                player.using_special = false;
                player.special_thrown = false;
                ptf.translation.x = tank_feet.x;
                ptf.translation.y = tank_feet.y + 3.0 + SPRITE_OFFSET_Y;
                if let Some(mut v) = vis {
                    *v = Visibility::Hidden;
                }
                body.color = Color::NONE;
            }
            for mut gv in &mut set.p3() {
                *gv = Visibility::Hidden;
            }
            emit_sfx(&mut env.fb.sfx, Sfx::TileBreakWood);
        }
    }

    // 4) Step each TankBroTank and collect turret / crush / eject / destruction actions.
    struct TurretWork {
        turret_e: Entity,
        tank_feet: Vec2,
        facing: f32,
        offset: Vec2,
        hurt: bool,
        fire: bool,
        switch_gun: bool,
    }
    struct CrushWork {
        unit_center: Vec2,
        unit_radius: f32,
        unit_dmg: i32,
        unit_vx: f32,
        ground_hits: Vec<(Vec2, f32, i32)>,
    }

    let mut turret_work: Vec<TurretWork> = Vec::new();
    let mut crush_work: Vec<CrushWork> = Vec::new();
    let mut landed_waves: Vec<Vec2> = Vec::new();
    let mut destroyed_tanks: Vec<(Entity, Vec2, bool)> = Vec::new();
    let mut sync_hero: Option<(Vec2, f32)> = None;
    let mut do_eject: Option<(Vec2, Vec2)> = None; // (feet, vel)

    for (te, mut tank, mut tf, mut sprite, children) in &mut set.p0() {
        let is_piloted = piloting == Some(te);
        let mut feet = tf.translation.truncate() - Vec2::new(0.0, TANK_OFFSET_Y);

        // Handle forced eject or voluntary leave (`pilot_time >= 0.2 s`).
        if is_piloted {
            let leave_vy = if let Some(evy) = pending_eject {
                Some(evy)
            } else if tank.hp <= 0 {
                Some(150.0)
            } else if !just_entered && drive.leave && pilot_time >= TANK_PILOT_LEAVE_DELAY {
                Some(130.0)
            } else {
                None
            };
            if let Some(vy) = leave_vy {
                do_eject = Some((
                    Vec2::new(feet.x, (feet.y + 32.0).max(-6.0)),
                    Vec2::new(tank.vel.x, vy),
                ));
                piloting = None;
                pending_eject = None;
                if tank.hp <= 0 {
                    destroyed_tanks.push((te, feet, true));
                    continue;
                }
            }
        } else if tank.hp <= 0 {
            destroyed_tanks.push((te, feet, false));
            continue;
        }

        let piloted_now = piloting == Some(te);
        let t_input = if piloted_now && !just_entered {
            drive
        } else {
            TankInput::default()
        };

        // Hatch proximity check (`TankBroTank.cs:548-558`).
        tank.hatch_open = piloted_now
            || hero_info.is_some_and(|(hfeet, alive)| {
                if !alive {
                    return false;
                }
                let hcenter = hfeet + Vec2::new(0.0, SPRITE_OFFSET_Y);
                (hcenter.x - feet.x).abs() < 24.0 && (hcenter.y - (feet.y + 22.0)).abs() < 16.0
            });

        // Double-tap dash detection while piloting (`TankBroTank.StartDashing`).
        let cur_dir: i8 = if t_input.move_x > 0.1 {
            1
        } else if t_input.move_x < -0.1 {
            -1
        } else {
            0
        };
        if tank.tap_timer > 0.0 {
            tank.tap_timer = (tank.tap_timer + dt).min(1.0);
        }
        let mut dash_triggered = false;
        if piloted_now && cur_dir != 0 && cur_dir != tank.was_move_dir {
            if cur_dir == tank.tap_dir
                && tank.tap_timer > 0.0
                && tank.tap_timer <= TANK_DASH_TAP_WINDOW
            {
                dash_triggered = true;
                tank.tap_timer = 0.0;
                tank.tap_dir = 0;
            } else {
                tank.tap_dir = cur_dir;
                tank.tap_timer = dt.max(0.001);
            }
        }
        tank.was_move_dir = cur_dir;

        // Track how long tank has faced the same direction (`facingDirectionTime > 0.2`).
        let prev_facing = tank.facing;
        if piloted_now && tank.boost == BoostPhase::None {
            if cur_dir > 0 {
                tank.facing = 1.0;
            } else if cur_dir < 0 {
                tank.facing = -1.0;
            }
        }
        if (tank.facing - prev_facing).abs() > 0.5 {
            tank.facing_time = 0.0;
        } else {
            tank.facing_time += dt;
        }

        // Start boost wind-up (`TankBroTank.cs:653-665`).
        if dash_triggered
            && tank.facing_time > 0.2
            && tank.boost == BoostPhase::None
            && tank.charges > 0
        {
            tank.boost = BoostPhase::WindUp;
            tank.frame = 0;
            tank.boost_hold = 0.0;
            tank.boost_dir = tank.facing;
            tank.vel.x = 0.0;
            emit_sfx(&mut env.fb.sfx, Sfx::Cannon);
        }

        let mut turret_offset = Vec2::ZERO;

        // Boost state machine (`TankBroTank.cs:277-325, 422-485`).
        match tank.boost {
            BoostPhase::WindUp => {
                tank.vel.x = 0.0;
                let holding_dir = (tank.boost_dir > 0.0 && t_input.move_x > 0.1)
                    || (tank.boost_dir < 0.0 && t_input.move_x < -0.1);
                if !holding_dir {
                    tank.boost = BoostPhase::None;
                    tank.frame = 0;
                    tank.boost_hold = 0.0;
                    tank.cur_speed = TANK_SPEED;
                } else {
                    let f = tank.frame.clamp(0, 4) as usize;
                    turret_offset = BOOST_WINDUP_TURRET_OFF[f];
                    tank.boost_hold += dt;
                    if tank.boost_hold >= BOOST_WINDUP_RATES[f] {
                        tank.boost_hold -= BOOST_WINDUP_RATES[f];
                        tank.frame += 1;
                        if tank.frame >= 5 {
                            tank.boost = BoostPhase::Boost;
                            tank.charges = tank.charges.saturating_sub(1);
                            tank.fuel = 1.0;
                            tank.cur_speed = TANK_SPEED * 2.0;
                            tank.vel.x = tank.cur_speed * tank.boost_dir;
                            tank.vel.y = 90.0;
                            tank.grounded = false;
                            tank.frame = 0;
                            tank.boost_hold = 0.0;
                            emit_sfx(&mut env.fb.sfx, Sfx::Rocket);
                        }
                    }
                }
            }
            BoostPhase::Boost => {
                tank.facing = tank.boost_dir;
                tank.vel.x = tank.cur_speed * tank.boost_dir;
                let dir = tank.boost_dir;
                crush_work.push(CrushWork {
                    unit_center: Vec2::new(feet.x + 8.0 * dir, feet.y + 2.0),
                    unit_radius: 15.0,
                    unit_dmg: 25,
                    unit_vx: tank.vel.x,
                    ground_hits: vec![(Vec2::new(feet.x + 10.0 * dir, feet.y + 20.0), 19.0, 15)],
                });
                if tank.fuel > 0.0 {
                    tank.cur_speed = (tank.fuel * TANK_SPEED * 2.5
                        + (1.0 - tank.fuel) * TANK_SPEED * 3.5)
                        .clamp(TANK_SPEED * 2.0, TANK_SPEED * 3.5);
                    tank.fuel = (tank.fuel - dt).max(0.0);
                } else {
                    tank.cur_speed -= TANK_SPEED * 4.0 * dt;
                    if tank.cur_speed <= TANK_SPEED {
                        tank.cur_speed = TANK_SPEED;
                        tank.boost = BoostPhase::None;
                        if !piloted_now {
                            tank.vel.x = 0.0;
                        }
                    }
                }
            }
            BoostPhase::None => {
                // Horizontal driving (`TankBroTank.AddSpeedLeft/Right`).
                if piloted_now && (!tank.landing || !tank.grounded) && cur_dir != 0 {
                    let target = cur_dir as f32 * TANK_SPEED;
                    let accel = TANK_SPEED * 4.0;
                    if cur_dir > 0 {
                        tank.vel.x = (tank.vel.x + accel * dt).min(target);
                    } else {
                        tank.vel.x = (tank.vel.x - accel * dt).max(target);
                    }
                } else if tank.grounded {
                    tank.vel.x = apply_ground_friction(tank.vel.x, dt);
                }

                // Jump take-off (`TankBroTank.Jump` / `ChangeFrame`).
                if piloted_now
                    && t_input.jump
                    && tank.grounded
                    && !tank.lifting_off
                    && !tank.landing
                {
                    tank.lifting_off = true;
                    tank.lift_frames = 1;
                    tank.counter = 0.0;
                    emit_sfx(&mut env.fb.sfx, Sfx::TankWindup);
                }
            }
        }

        // Liftoff & landing animation steps (`TankBroTank.ChangeFrame`).
        if tank.lifting_off {
            tank.counter += dt;
            if tank.counter >= 0.0667 {
                tank.counter -= 0.0667;
                tank.lift_frames += 1;
                if tank.lift_frames == 3 && t_input.jump {
                    emit_sfx(&mut env.fb.sfx, Sfx::TankLiftoff);
                }
                if tank.lift_frames == 3 && !t_input.jump {
                    tank.lifting_off = false;
                    tank.landing = true;
                    tank.land_frames = 3;
                    tank.lift_frames = 0;
                } else if tank.lift_frames > 3 || tank.boost == BoostPhase::Boost {
                    tank.lifting_off = false;
                    tank.lift_frames = 0;
                    if t_input.jump && standing_on_solid(&grid, feet, TANK_HALF.x) {
                        tank.vel.y = TANK_JUMP_FORCE;
                        tank.grounded = false;
                        if let Some(sh) = env.fb.shake.as_deref_mut() {
                            sh.add(0.2);
                        }
                    }
                }
            }
            if tank.lift_frames > 1 {
                turret_offset.y = -1.0;
            }
        } else if tank.landing {
            let step = if tank.land_frames <= 1 {
                0.0334
            } else {
                0.0667
            };
            tank.counter += dt;
            if tank.counter >= step {
                tank.counter -= step;
                tank.land_frames += 1;
                if tank.land_frames > 4 {
                    tank.landing = false;
                    tank.land_frames = 0;
                    tank.counter = 0.0;
                }
            }
            turret_offset.y = match tank.land_frames {
                2 => -1.0,
                4 => 1.0,
                _ => 0.0,
            };
        } else if tank.grounded && tank.boost == BoostPhase::None && tank.vel.x.abs() > 5.0 {
            tank.counter += dt;
            if tank.counter >= TANK_RUN_FRAME_RATE {
                tank.counter -= TANK_RUN_FRAME_RATE;
                tank.frame = (tank.frame + 1) % 3;
                tank.bob_frame += 1;
                if (tank.bob_frame / 2) % 2 == 0 {
                    turret_offset.y = 1.0;
                } else {
                    let dir = tank.facing;
                    crush_work.push(CrushWork {
                        unit_center: Vec2::new(feet.x + 8.0 * dir, feet.y + 2.0),
                        unit_radius: 10.0,
                        unit_dmg: 5,
                        unit_vx: tank.vel.x,
                        ground_hits: vec![
                            (Vec2::new(feet.x + 10.0 * dir, feet.y + 12.0), 11.0, 4),
                            (Vec2::new(feet.x + 10.0 * dir, feet.y + 21.0), 11.0, 1),
                        ],
                    });
                }
            }
        }

        // Gravity & terrain collision (no left or top culling!).
        let was_grounded = tank.grounded;
        let pre_vy = tank.vel.y;
        tank.vel.y = (tank.vel.y - GRAVITY * dt).max(TANK_MAX_FALL);
        let (moved, hit_x, hit_y) = move_and_collide(&grid, feet, TANK_HALF, tank.vel * dt);
        feet = moved;
        if hit_x && tank.boost != BoostPhase::Boost {
            tank.vel.x = 0.0;
        }
        if hit_y {
            if tank.vel.y < 0.0 {
                tank.grounded = true;
                tank.vel.y = 0.0;
                if !was_grounded && pre_vy < -60.0 {
                    if tank.boost != BoostPhase::Boost {
                        tank.vel.x = 0.0;
                    }
                    tank.landing = true;
                    tank.land_frames = 1;
                    tank.counter = 0.0;
                    landed_waves.push(feet);
                    emit_sfx(&mut env.fb.sfx, Sfx::TankLand);
                    if let Some(sh) = env.fb.shake.as_deref_mut() {
                        sh.add(0.2);
                    }
                } else if !was_grounded {
                    emit_sfx(&mut env.fb.sfx, Sfx::TankTouch);
                }
            } else {
                tank.vel.y = 0.0;
            }
        } else {
            tank.grounded = standing_on_solid(&grid, feet, TANK_HALF.x);
            if tank.grounded && tank.vel.y < 0.0 {
                tank.vel.y = 0.0;
            }
        }

        // Bottom chasm check only (never cull off-screen left or top!).
        // Threshold `-TILE * 2.5` (-40 px) sits above player chasm death
        // (`-TILE * 3.0`, -48 px) so a piloting Tank Bro ejects cleanly.
        if feet.y < -TILE * 2.5 {
            if piloted_now {
                do_eject = Some((Vec2::new(feet.x, -6.0), Vec2::new(0.0, 150.0)));
                piloting = None;
            }
            destroyed_tanks.push((te, feet, false));
            continue;
        }

        // Apply body transform, sprite cell & hurt look.
        tf.translation.x = feet.x;
        tf.translation.y = feet.y + TANK_OFFSET_Y;
        sprite.flip_x = tank.facing < 0.0;
        let hurt = tank.shield_damage > TANK_HURT_THRESHOLD;
        sprite.color = if hurt {
            Color::srgb(1.0, 0.48, 0.48)
        } else {
            Color::WHITE
        };

        let (col, row) = if tank.boost == BoostPhase::WindUp {
            (tank.frame.clamp(0, 4) as usize, 2)
        } else if tank.landing {
            ((20 + tank.land_frames.clamp(1, 4)) as usize, 1)
        } else if tank.lifting_off {
            ((11 + tank.lift_frames.clamp(1, 3)) as usize, 1)
        } else if !tank.grounded {
            let air_col = if tank.vel.y > 100.0 {
                1
            } else if tank.vel.y > 66.0 {
                2
            } else if tank.vel.y > 33.0 {
                3
            } else if tank.vel.y > 0.0 {
                4
            } else if tank.vel.y > -33.0 {
                5
            } else if tank.vel.y > -66.0 {
                6
            } else {
                7
            };
            (air_col, 1)
        } else if tank.vel.x.abs() > 5.0 {
            ((tank.frame.rem_euclid(3)) as usize, 0)
        } else {
            (0, 0)
        };
        sprite.rect = Some(cell_rect(col, row));

        if piloted_now {
            sync_hero = Some((feet, tank.facing));
        }

        for child in children.iter() {
            turret_work.push(TurretWork {
                turret_e: child,
                tank_feet: feet,
                facing: tank.facing,
                offset: turret_offset,
                hurt,
                fire: piloted_now && t_input.fire,
                switch_gun: piloted_now && t_input.switch_gun,
            });
        }
    }

    // 5) Step child TankTurrets (`TankBroTankTurret.cs:57-360`).
    let mut spawn_shells: Vec<(Vec2, f32)> = Vec::new();
    let mut spawn_cannons: Vec<(Vec2, f32)> = Vec::new();
    let mut tq = set.p1();
    for tw in turret_work {
        let Ok((mut turret, mut ttf, mut tsprite)) = tq.get_mut(tw.turret_e) else {
            continue;
        };
        ttf.translation.x = tw.offset.x * tw.facing;
        ttf.translation.y = tw.offset.y;
        tsprite.flip_x = tw.facing < 0.0;
        tsprite.color = if tw.hurt {
            Color::srgb(1.0, 0.48, 0.48)
        } else {
            Color::WHITE
        };

        if tw.switch_gun {
            let next_gun = match turret.gun {
                TankGun::Shell => TankGun::Cannon,
                TankGun::Cannon => TankGun::Shell,
            };
            if !turret.switching {
                turret.frame = match next_gun {
                    TankGun::Cannon => 0,
                    TankGun::Shell => 20,
                };
            }
            turret.gun = next_gun;
            turret.switching = true;
            turret.firing = false;
            turret.queued = false;
            turret.counter = 0.0;
            emit_sfx(&mut env.fb.sfx, Sfx::Reload);
        }

        if tw.fire {
            if turret.switching {
                turret.queued = true;
            } else if !turret.firing {
                turret.firing = true;
                turret.counter = 0.0;
                turret.frame = 0;
            } else {
                match turret.gun {
                    TankGun::Shell => {
                        if turret.frame >= 8 {
                            turret.counter = 0.0;
                            turret.frame = 0;
                        } else if turret.frame >= 6 {
                            turret.queued = true;
                        }
                    }
                    TankGun::Cannon => {
                        if turret.frame >= 9 {
                            turret.counter = 0.0;
                            turret.frame = 0;
                        } else if turret.frame >= 7 {
                            turret.queued = true;
                        }
                    }
                }
            }
        }

        if turret.switching {
            turret.counter += dt;
            while turret.counter >= TANK_TURRET_FRAME_RATE && turret.switching {
                turret.counter -= TANK_TURRET_FRAME_RATE;
                match turret.gun {
                    TankGun::Shell => {
                        turret.frame -= 1;
                        if turret.frame <= 0 {
                            turret.frame = 0;
                            turret.switching = false;
                        }
                    }
                    TankGun::Cannon => {
                        turret.frame += 1;
                        if turret.frame >= 20 {
                            turret.frame = 20;
                            turret.switching = false;
                        }
                    }
                }
                tsprite.rect = Some(cell_rect(turret.frame.clamp(0, 20) as usize, 1));
            }
            if !turret.switching && turret.queued {
                turret.queued = false;
                turret.firing = true;
                turret.frame = 0;
                turret.counter = 0.0;
            }
        } else if turret.firing {
            turret.counter += dt;
            while turret.counter >= TANK_TURRET_FRAME_RATE && turret.firing {
                turret.counter -= TANK_TURRET_FRAME_RATE;
                turret.frame += 1;
                match turret.gun {
                    TankGun::Shell => {
                        if turret.frame == 4 {
                            turret.counter -= TANK_TURRET_FRAME_RATE;
                        } else if turret.frame == 5 {
                            turret.counter -= TANK_TURRET_FRAME_RATE * 2.0;
                        } else if turret.frame == 6 {
                            spawn_shells.push((
                                Vec2::new(tw.tank_feet.x + 17.0 * tw.facing, tw.tank_feet.y + 33.0),
                                tw.facing,
                            ));
                        } else if turret.frame == 9 && turret.queued {
                            turret.frame = 1;
                            turret.queued = false;
                        } else if turret.frame >= 10 {
                            if turret.queued {
                                turret.frame = 0;
                                turret.queued = false;
                            } else {
                                turret.frame = 0;
                                turret.firing = false;
                            }
                        }
                        tsprite.rect = Some(cell_rect(turret.frame.clamp(0, 9) as usize, 0));
                    }
                    TankGun::Cannon => {
                        if turret.frame == 3 {
                            turret.counter -= TANK_TURRET_FRAME_RATE * 2.0;
                        } else if turret.frame == 4 {
                            turret.counter -= TANK_TURRET_FRAME_RATE * 3.0;
                        } else if turret.frame == 5 {
                            turret.counter -= TANK_TURRET_FRAME_RATE * 4.0;
                        } else if turret.frame == 6 {
                            turret.counter -= TANK_TURRET_FRAME_RATE * 5.0;
                        } else if turret.frame == 7 {
                            spawn_cannons.push((
                                Vec2::new(tw.tank_feet.x + 24.0 * tw.facing, tw.tank_feet.y + 22.0),
                                tw.facing,
                            ));
                        } else if turret.frame == 10 && turret.queued {
                            turret.frame = 1;
                            turret.queued = false;
                        } else if turret.frame >= 11 {
                            if turret.queued {
                                turret.frame = 0;
                                turret.queued = false;
                            } else {
                                turret.frame = 0;
                                turret.firing = false;
                            }
                        }
                        tsprite.rect = Some(cell_rect(turret.frame.clamp(0, 10) as usize, 2));
                    }
                }
            }
        } else {
            let idle_row = match turret.gun {
                TankGun::Shell => 0,
                TankGun::Cannon => 2,
            };
            tsprite.rect = Some(cell_rect(0, idle_row));
        }
    }

    for (pos, dir) in spawn_shells {
        spawn_tank_shell(
            &mut commands,
            pos,
            dir,
            env.sprites.as_deref(),
            &mut env.fb.sfx,
            &mut env.fb.vfx,
        );
    }
    for (pos, dir) in spawn_cannons {
        spawn_tank_cannon(
            &mut commands,
            pos,
            dir,
            env.sprites.as_deref(),
            &mut env.fb.sfx,
            &mut env.fb.vfx,
        );
    }

    // 6) Apply driving/boosting crush against Mooks & terrain.
    for cw in crush_work {
        {
            let mut mq = set.p5();
            damage_mooks_in_rect(
                &mut commands,
                &mut mq,
                doodad_sprites.as_deref(),
                &mut env.fb.sfx,
                &mut env.fb.vfx,
                &mut env.fb.booms,
                cw.unit_center,
                Vec2::splat(cw.unit_radius),
                cw.unit_dmg,
                Vec2::new(cw.unit_vx, 40.0),
                None,
            );
        }
        for (gpos, grad, gdmg) in cw.ground_hits {
            damage_ground_range(&mut grid, &mut env.fb, gpos, grad, gdmg);
        }
    }

    for wpos in landed_waves {
        spawn_ground_wave(
            &mut commands,
            WaveKind::Poof,
            wpos + Vec2::new(0.0, 10.0),
            64.0,
            true,
            true,
        );
    }

    // 7) Sync hero position while piloting OR eject on leave / destruction.
    if let Some((eject_feet, eject_vel)) = do_eject {
        if let Some(b) = env.fb.buffs.as_deref_mut() {
            b.tank_bro.piloting = None;
            b.tank_bro.pilot_time = 0.0;
            b.tank_bro.drive = TankInput::default();
            b.tank_bro.eject = None;
        }
        if let Ok((mut player, mut ptf, mut body, vis, life, _)) = set.p2().single_mut() {
            player.vel = eject_vel;
            player.grounded = false;
            ptf.translation.x = eject_feet.x;
            ptf.translation.y = eject_feet.y + SPRITE_OFFSET_Y;
            if let Some(mut v) = vis {
                *v = Visibility::Inherited;
            }
            body.color = Color::WHITE;
            if let Some(mut l) = life {
                l.invuln = l.invuln.max(0.15);
            }
        }
        for mut gv in &mut set.p3() {
            *gv = Visibility::Inherited;
        }
    } else if let Some((tfeet, tfacing)) = sync_hero
        && let Ok((mut player, mut ptf, mut body, vis, ..)) = set.p2().single_mut()
    {
        player.facing = tfacing;
        player.vel = Vec2::ZERO;
        ptf.translation.x = tfeet.x;
        ptf.translation.y = tfeet.y + 3.0 + SPRITE_OFFSET_Y;
        if let Some(mut v) = vis {
            *v = Visibility::Hidden;
        }
        body.color = Color::NONE;
    }

    // 8) Explode and despawn destroyed tanks.
    for (te, tfeet, big_boom) in destroyed_tanks {
        let radius = if big_boom { 72.0 } else { 48.0 };
        if let Some(booms) = env.fb.booms.as_deref_mut() {
            booms.write(Explosion {
                pos: tfeet + Vec2::new(0.0, 12.0),
                radius,
                damage: 20,
                units: UnitBlast::new(radius, 32.0, 200.0, 150.0).raised(-6.0),
            });
        }
        if let Some(sh) = env.fb.shake.as_deref_mut() {
            sh.add(1.0);
        }
        emit_sfx(&mut env.fb.sfx, Sfx::Explosion);
        emit_vfx(
            &mut env.fb.vfx,
            VfxEvent::Plumes {
                pos: tfeet + Vec2::new(0.0, 12.0),
                count: 5,
                speed: 200.0,
            },
        );
        commands.entity(te).try_despawn();
    }
}
