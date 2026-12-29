//! **MacBrover (`id = 5`, `McBrover.cs` + `SachelPack.cs` + `SachelPackTurkey.cs`)**
//! — exact 1-to-1 parity module.
//!
//! Extracted from `McBrover.cs`, `SachelPack.cs`, `SachelPackTurkey.cs`, and the
//! serialized Unity prefabs (`McBrover`, `Sachel Pack`, `Sachel Pack Turkey`):
//! - **Primary (`SachelPack`):** lobs a 1.0 s sticky dynamite charge from
//!   `(X + 6*dir, Y + 6.5)` at `vx = 100*dir + 0.7*xI`,
//!   `vy = 100 + 0.5*max(yI, 0)` (ducking short-lob: `vx * 0.5, vy = 70`).
//!   Sticks immediately to nearby walls/ceilings (`CheckSpawnPoint`: 16 px left,
//!   12 px right, 26 px up; unsticks if terrain is destroyed) OR sticks to
//!   living Mooks in flight (`TryStickToUnit`), making them panic/run around
//!   until the 28 px, 25-damage fiery blast detonates (`BurnUnitsAround` +
//!   ground `FirePatch`). Bounces off floors/walls (`bounceX = 0.7, bounceY = 0.3,
//!   friction = 0.4, gravity = 600`) after which `stickyToUnits` clears.
//! - **Special (`SachelPackTurkey`):** instant `PressSpecial()` (no 4-frame
//!   grenade windup). Throws a 32×32 4-frame (`0.10 s/frame`) explosive turkey
//!   decoy (`life = 6.0 s`, `range = 80 px`, `damage = 35`, `gravity = 600`,
//!   `bounceX = 0.7, bounceY = 0.3, friction = 0.4`, `heightOffGround = 6.0`;
//!   ducking throw: `vx = 35*dir + 0.3*xI, vy = 70`). Lures nearby Mooks within
//!   `200 × 100 px` (`Map.AttractMooks`) so they forget the player and walk
//!   straight toward the turkey without firing. Pressing Special a 2nd time
//!   detonates the active turkey immediately WITHOUT spending ammo — even when
//!   `special_ammo == 0`.

use bevy::prelude::*;

use crate::assets::bro_defs::{BroDef, ProjectileDef};
use crate::audio::Sfx;
use crate::doodads::{Blaze, FirePatch};
use crate::input::PlayerInput;
use crate::parallax::TILE;
use crate::terrain::{TerrainGrid, collides_solid_centered};
use crate::vfx::VfxEvent;

use super::super::movement::raycast_solid_terrain;
use super::super::specials::Grenade;
use super::super::weapons::throw_of;
use super::super::{
    ActiveSpecialBuffs, Bullet, Explosion, Player, PlayerFeedback, PlayerSprites, Z_BULLET,
    emit_sfx, emit_vfx,
};
use super::{BodyLook, BroCtx, Motion, punch};

/// `McBrover.UseFire` / `UseSpecial`: spawn offset from feet `(X + 6*dir, Y + 6.5)`.
pub(crate) const SPAWN_OFFSET_X: f32 = 6.0;
pub(crate) const SPAWN_OFFSET_Y: f32 = 6.5;

/// `McBrover.UseFire` / `UseSpecial`: standing/air throw velocity components.
pub(crate) const THROW_VX: f32 = 100.0;
pub(crate) const THROW_VY: f32 = 100.0;
pub(crate) const THROW_INHERIT_X: f32 = 0.7;
pub(crate) const THROW_INHERIT_Y: f32 = 0.5;

/// `McBrover.FireWeapon` / `UseSpecial`: ducking short-lob parameters.
pub(crate) const DUCK_DYNAMITE_VX_MULT: f32 = 0.5;
pub(crate) const DUCK_TURKEY_VX: f32 = 35.0;
pub(crate) const DUCK_TURKEY_INHERIT_X: f32 = 0.3;
pub(crate) const DUCK_THROW_VY: f32 = 70.0;

/// `SachelPack.ApplyGravity`: `yI -= 600f * t`.
pub(crate) const SACHEL_GRAVITY: f32 = 600.0;

/// Serialized `Sachel Pack.prefab` & `Sachel Pack Turkey.prefab` bounce/friction.
pub(crate) const BOUNCE_X: f32 = 0.7;
pub(crate) const BOUNCE_Y: f32 = 0.3;
pub(crate) const BOUNCE_CEILING_Y: f32 = 0.4;
pub(crate) const FRICTION_X: f32 = 0.4;
pub(crate) const FLOOR_SETTLE_VY: f32 = -40.0;

/// Serialized `Sachel Pack.prefab` parameters.
pub(crate) const DYNAMITE_LIFE: f32 = 1.0;
pub(crate) const DYNAMITE_RANGE: f32 = 28.0;
pub(crate) const DYNAMITE_DAMAGE: i32 = 25;
pub(crate) const DYNAMITE_HEIGHT_OFF_GROUND: f32 = 2.0;

/// Serialized `Sachel Pack Turkey.prefab` parameters.
pub(crate) const TURKEY_LIFE: f32 = 6.0;
pub(crate) const TURKEY_RANGE: f32 = 80.0;
pub(crate) const TURKEY_DAMAGE: i32 = 35;
pub(crate) const TURKEY_HEIGHT_OFF_GROUND: f32 = 6.0;
pub(crate) const TURKEY_FRAME_RATE: f32 = 0.10;
pub(crate) const TURKEY_ATTRACT_X: f32 = 200.0;
pub(crate) const TURKEY_ATTRACT_Y: f32 = 100.0;

/// Runtime sticking & fuse state for MacBrover's `SachelPack` primary dynamite.
#[derive(Component, Clone, Copy, Debug)]
pub struct SachelPackSticky {
    /// Living Mook entity this dynamite is currently stuck to (`SachelPack.stuckToUnit`).
    pub stuck_unit: Option<Entity>,
    /// Offset from the stuck Mook's Transform center (`x` is stored in facing-local space).
    pub stuck_local_offset: Vec2,
    /// `SachelPack.stickToDeadUnit`: it stays on the body of a thrown mook.
    pub stick_to_dead: bool,
    /// True until first terrain stick/bounce (`SachelPack.stickyToUnits`).
    pub sticky_to_units: bool,
    pub stuck_left: bool,
    pub stuck_right: bool,
    pub stuck_up: bool,
    pub height_off_ground: f32,
    pub spark_timer: f32,
}

impl SachelPackSticky {
    pub(crate) fn free(stick: SpawnStick) -> Self {
        Self {
            stuck_unit: None,
            stuck_local_offset: Vec2::ZERO,
            stick_to_dead: false,
            sticky_to_units: !stick.any(),
            stuck_left: stick.stuck_left,
            stuck_right: stick.stuck_right,
            stuck_up: stick.stuck_up,
            height_off_ground: DYNAMITE_HEIGHT_OFF_GROUND,
            spark_timer: 0.05,
        }
    }

    pub fn is_wall_stuck(&self) -> bool {
        self.stuck_left || self.stuck_right || self.stuck_up
    }
}

/// Runtime lure & sticking state for MacBrover's `SachelPackTurkey` special decoy.
#[derive(Component, Clone, Copy, Debug)]
pub struct TurkeyLure {
    pub stuck_left: bool,
    pub stuck_right: bool,
    pub stuck_up: bool,
    pub height_off_ground: f32,
    pub anim_time: f32,
}

impl TurkeyLure {
    pub fn is_wall_stuck(&self) -> bool {
        self.stuck_left || self.stuck_right || self.stuck_up
    }
}

/// Outcome of `SachelPack.CheckSpawnPoint()` wall/ceiling proximity sticking.
#[derive(Clone, Copy, Default)]
pub(crate) struct SpawnStick {
    pub(crate) stuck_left: bool,
    pub(crate) stuck_right: bool,
    pub(crate) stuck_up: bool,
}

impl SpawnStick {
    pub(crate) fn any(&self) -> bool {
        self.stuck_left || self.stuck_right || self.stuck_up
    }
}

/// Exact `SachelPack.CheckSpawnPoint()` wall/ceiling stick raycasts on spawn:
/// - Throwing left (`vx < 0`): raycast `16 px` left from `(x + 6, y)`
/// - Throwing right (`vx > 0`): raycast `12 px` right from `(x - 6, y)`
/// - If neither stuck: raycast `26 px` up from `(x, y - 6)`
pub(crate) fn check_spawn_stick(
    grid: &TerrainGrid,
    pos: &mut Vec2,
    vel: &mut Vec2,
    height_off_ground: f32,
) -> SpawnStick {
    let mut res = SpawnStick {
        stuck_left: false,
        stuck_right: false,
        stuck_up: false,
    };
    if vel.x < 0.0 {
        let start = Vec2::new(pos.x + 6.0, pos.y);
        if let Some((_, col, _)) = raycast_solid_terrain(grid, start, Vec2::NEG_X, 16.0) {
            res.stuck_left = true;
            pos.x = col as f32 * TILE + TILE * 0.5 + height_off_ground;
            *vel = Vec2::ZERO;
        }
    } else if vel.x > 0.0 {
        let start = Vec2::new(pos.x - 6.0, pos.y);
        if let Some((_, col, _)) = raycast_solid_terrain(grid, start, Vec2::X, 12.0) {
            res.stuck_right = true;
            pos.x = col as f32 * TILE - TILE * 0.5 - height_off_ground;
            *vel = Vec2::ZERO;
        }
    }
    if !res.stuck_left && !res.stuck_right {
        let start = Vec2::new(pos.x, pos.y - 6.0);
        if let Some((_, _, row)) = raycast_solid_terrain(grid, start, Vec2::Y, 26.0) {
            res.stuck_up = true;
            pos.y = row as f32 * TILE - TILE * 0.5 - height_off_ground;
            *vel = Vec2::ZERO;
        }
    }
    res
}

/// Exact `Projectile.SetRotation` for `SachelPack`: aligns sprite along flight arc.
pub(crate) fn sachel_rotation(vel: Vec2) -> (Quat, bool) {
    if vel.length_squared() < 25.0 {
        return (Quat::IDENTITY, false);
    }
    if vel.x >= 0.0 {
        let ang = vel.y.atan2(vel.x.max(0.01));
        (Quat::from_rotation_z(ang), false)
    } else {
        let ang = (-vel.y).atan2(-vel.x);
        (Quat::from_rotation_z(ang), true)
    }
}

/// Exact `SachelPackTurkey.SetRotation`: settles upright (`0°`) when nearly
/// stationary (`|xI| < 10 && |yI| < 50`), otherwise tilts along its arc.
fn turkey_rotation(vel: Vec2) -> Quat {
    if vel.x.abs() < 10.0 && vel.y.abs() < 50.0 {
        Quat::IDENTITY
    } else if vel.x < 0.0 {
        let ang = vel.y.atan2(-vel.x);
        Quat::from_rotation_z(-ang * 0.45)
    } else {
        let ang = vel.y.atan2(vel.x);
        Quat::from_rotation_z(ang * 0.45)
    }
}

fn dynamite(def: &BroDef) -> ProjectileDef {
    ProjectileDef {
        life: DYNAMITE_LIFE,
        explode_range: DYNAMITE_RANGE,
        damage: DYNAMITE_DAMAGE,
        gravity: SACHEL_GRAVITY,
        bounce_x: BOUNCE_X,
        bounce_y: BOUNCE_Y,
        friction: FRICTION_X,
        ..def.projectile
    }
}

pub(crate) fn spawn_sachel(
    commands: &mut Commands,
    image: Handle<Image>,
    def: ProjectileDef,
    pos: Vec2,
    vel: Vec2,
    sticky: SachelPackSticky,
) {
    let (rot, flip_x) = sachel_rotation(vel);
    commands.spawn((
        Bullet {
            vel,
            life: def.life,
            anim_time: 0.0,
            def,
            pierce_left: 1,
            hit_cooldown: 0.0,
        },
        sticky,
        Sprite {
            image,
            rect: Some(Rect::new(0.0, 0.0, def.frame_w, def.frame_h)),
            custom_size: Some(Vec2::new(def.draw_w, def.draw_h)),
            flip_x,
            ..default()
        },
        Transform {
            translation: pos.extend(Z_BULLET),
            rotation: rot,
            ..default()
        },
    ));
}

/// `ThrowBackMook` of `McBrover` and `BroGummer`: they stick a satchel to the
/// mook, 10 px above his feet, before they throw him.
pub(crate) fn stick_to_thrown(
    commands: &mut Commands,
    bro: &BroDef,
    sprites: &PlayerSprites,
    (mook, center, feet): (Entity, Vec2, Vec2),
) {
    let (def, image) = match bro.id {
        5 => (dynamite(bro), sprites.projectile.clone()),
        37 => (super::burt_brommer::SATCHEL, Some(sprites.grenade.clone())),
        _ => return,
    };
    let at = feet + Vec2::new(0.0, 10.0);
    let sticky = SachelPackSticky {
        stuck_unit: Some(mook),
        stuck_local_offset: at - center,
        stick_to_dead: true,
        ..SachelPackSticky::free(SpawnStick::default())
    };
    spawn_sachel(
        commands,
        image.unwrap_or_default(),
        def,
        at,
        Vec2::ZERO,
        sticky,
    );
}

/// `McBrover.UseFire` / `FireWeapon`: throws a sticky `SachelPack` dynamite charge.
#[allow(clippy::too_many_arguments)]
pub(crate) fn fire_dynamite(
    commands: &mut Commands,
    player: &mut Player,
    def: &BroDef,
    sprites: &PlayerSprites,
    grid: &TerrainGrid,
    input: &PlayerInput,
    fb: &mut PlayerFeedback<'_>,
    feet: Vec2,
) {
    let dir = player.facing;
    player.gun_frame = 3;
    player.gun_counter = 0.0;

    let mut spawn_pos = Vec2::new(feet.x + dir * SPAWN_OFFSET_X, feet.y + SPAWN_OFFSET_Y);
    let base_vx = dir * THROW_VX + player.vel.x * THROW_INHERIT_X;
    let base_vy = THROW_VY + player.vel.y.max(0.0) * THROW_INHERIT_Y;
    let duck_lob = player.ducking && player.grounded && input.move_y < -0.1;
    let mut vel = if duck_lob {
        Vec2::new(base_vx * DUCK_DYNAMITE_VX_MULT, DUCK_THROW_VY)
    } else {
        Vec2::new(base_vx, base_vy)
    };

    let stick = check_spawn_stick(grid, &mut spawn_pos, &mut vel, DYNAMITE_HEIGHT_OFF_GROUND);
    spawn_sachel(
        commands,
        sprites.projectile.clone().unwrap_or_default(),
        dynamite(def),
        spawn_pos,
        vel,
        SachelPackSticky::free(stick),
    );

    emit_sfx(&mut fb.sfx, Sfx::Melee);
    if stick.any() {
        emit_sfx(&mut fb.sfx, Sfx::TileBreakWood);
    }
}

/// `McBrover.PressSpecial` / `UseSpecial`: instantly throws a `SachelPackTurkey`
/// decoy (no 4-frame grenade throw windup).
#[allow(clippy::too_many_arguments)]
pub(crate) fn throw_turkey_special(
    commands: &mut Commands,
    player: &mut Player,
    def: &BroDef,
    sprites: &PlayerSprites,
    grid: &TerrainGrid,
    input: &PlayerInput,
    fb: &mut PlayerFeedback<'_>,
    feet: Vec2,
) {
    if player.special_ammo == 0 {
        return;
    }
    player.special_ammo -= 1;
    player.gun_frame = 3;
    player.gun_counter = 0.0;

    let dir = player.facing;
    let mut spawn_pos = Vec2::new(feet.x + dir * SPAWN_OFFSET_X, feet.y + SPAWN_OFFSET_Y);
    let duck_lob = player.ducking && player.grounded && input.move_y < -0.1;
    let mut vel = if duck_lob {
        Vec2::new(
            dir * DUCK_TURKEY_VX + player.vel.x * DUCK_TURKEY_INHERIT_X,
            DUCK_THROW_VY,
        )
    } else {
        Vec2::new(
            dir * THROW_VX + player.vel.x * THROW_INHERIT_X,
            THROW_VY + player.vel.y.max(0.0) * THROW_INHERIT_Y,
        )
    };

    let stick = check_spawn_stick(grid, &mut spawn_pos, &mut vel, TURKEY_HEIGHT_OFF_GROUND);
    let mut sdef = def.special;
    sdef.damage = TURKEY_DAMAGE;
    sdef.range = TURKEY_RANGE;

    let rot = turkey_rotation(vel);
    commands.spawn((
        Grenade {
            vel,
            life: TURKEY_LIFE,
            spin: 0.0,
            def: sdef,
            stuck: stick.any(),
        },
        TurkeyLure {
            stuck_left: stick.stuck_left,
            stuck_right: stick.stuck_right,
            stuck_up: stick.stuck_up,
            height_off_ground: TURKEY_HEIGHT_OFF_GROUND,
            anim_time: 0.0,
        },
        Sprite {
            image: sprites.special.clone().unwrap_or_default(),
            rect: Some(Rect::new(0.0, 0.0, sdef.frame_w, sdef.frame_h)),
            custom_size: Some(Vec2::new(sdef.draw_w, sdef.draw_h)),
            flip_x: dir < 0.0,
            ..default()
        },
        Transform {
            translation: spawn_pos.extend(Z_BULLET - 0.1),
            rotation: rot,
            ..default()
        },
    ));

    emit_sfx(&mut fb.sfx, Sfx::Melee);
    if stick.any() {
        emit_sfx(&mut fb.sfx, Sfx::TileBreakWood);
    }
}

/// Spawns `SachelPack.MakeEffects` fiery detonation (blast + ground `FirePatch`).
pub(crate) fn detonate_sachel_pack(
    commands: &mut Commands,
    booms: &mut MessageWriter<Explosion>,
    sfx: &mut Option<ResMut<Messages<Sfx>>>,
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
    pos: Vec2,
) {
    booms.write(Explosion {
        pos,
        radius: DYNAMITE_RANGE,
        damage: DYNAMITE_DAMAGE,
        throw: throw_of("SachelPack", DYNAMITE_RANGE, 0.0),
    });
    commands.spawn(Blaze::new(DYNAMITE_RANGE * 1.1, 5).at(pos));
    commands.spawn((
        FirePatch::new(2.2, 1),
        Transform::from_xyz(pos.x, pos.y, 0.0),
    ));
    emit_sfx(sfx, Sfx::Explosion);
    emit_vfx(vfx, VfxEvent::FlamePuff { pos });
}

/// Spawns `SachelPackTurkey.MakeEffects` massive fiery detonation (`range = 80`,
/// `damage = 35`, ground `FirePatch` spread + smoke/fire plumes).
pub(crate) fn detonate_turkey(
    commands: &mut Commands,
    booms: &mut MessageWriter<Explosion>,
    sfx: &mut Option<ResMut<Messages<Sfx>>>,
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
    pos: Vec2,
) {
    booms.write(Explosion {
        pos,
        radius: TURKEY_RANGE,
        damage: TURKEY_DAMAGE,
        throw: throw_of("SachelPackTurkey", TURKEY_RANGE, 0.0),
    });
    commands.spawn(Blaze::new(TURKEY_RANGE, 5).at(pos));
    for dx in [-24.0_f32, 0.0, 24.0] {
        commands.spawn((
            FirePatch::new(2.6, 2),
            Transform::from_xyz(pos.x + dx, pos.y, 0.0),
        ));
    }
    emit_sfx(sfx, Sfx::Explosion);
    emit_vfx(vfx, VfxEvent::HotFlash { pos, strength: 0.9 });
    for off in [
        Vec2::ZERO,
        Vec2::new(-22.0, 14.0),
        Vec2::new(22.0, 14.0),
        Vec2::new(0.0, 28.0),
    ] {
        emit_vfx(vfx, VfxEvent::FlamePuff { pos: pos + off });
    }
}

/// Re-verifies wall/ceiling support for a stuck `SachelPack` / `SachelPackTurkey`
/// (`SachelPack.HitWalls`). If the supporting terrain tile was destroyed,
/// unsticks the explosive so gravity pulls it down.
pub(crate) fn verify_wall_stick(
    grid: &TerrainGrid,
    pos: &mut Vec2,
    vel: &mut Vec2,
    stuck_left: &mut bool,
    stuck_right: &mut bool,
    stuck_up: &mut bool,
    height_off_ground: f32,
) {
    if *stuck_up {
        let start = Vec2::new(pos.x, pos.y - 6.0);
        if let Some((_, _, row)) =
            raycast_solid_terrain(grid, start, Vec2::Y, 14.0 + height_off_ground)
        {
            pos.y = row as f32 * TILE - TILE * 0.5 - height_off_ground;
            *vel = Vec2::ZERO;
        } else {
            *stuck_up = false;
        }
    }
    if *stuck_left {
        let start = Vec2::new(pos.x + 6.0, pos.y);
        if let Some((_, col, _)) =
            raycast_solid_terrain(grid, start, Vec2::NEG_X, 10.0 + height_off_ground)
        {
            pos.x = col as f32 * TILE + TILE * 0.5 + height_off_ground;
            *vel = Vec2::ZERO;
        } else {
            *stuck_left = false;
        }
    }
    if *stuck_right {
        let start = Vec2::new(pos.x - 6.0, pos.y);
        if let Some((_, col, _)) =
            raycast_solid_terrain(grid, start, Vec2::X, 10.0 + height_off_ground)
        {
            pos.x = col as f32 * TILE - TILE * 0.5 - height_off_ground;
            *vel = Vec2::ZERO;
        } else {
            *stuck_right = false;
        }
    }
}

/// Steps one `SachelPack` primary dynamite `Bullet` with exact `SachelPack.cs`
/// gravity, wall/floor/ceiling bouncing, unstick checks, fuse sparks, rotation,
/// and fiery detonation. Returns `true` if the entity was despawned.
#[allow(clippy::too_many_arguments)]
pub(crate) fn step_sachel_pack_bullet(
    commands: &mut Commands,
    entity: Entity,
    bullet: &mut Bullet,
    sticky: &mut SachelPackSticky,
    transform: &mut Transform,
    sprite: &mut Sprite,
    grid: &TerrainGrid,
    booms: &mut MessageWriter<Explosion>,
    sfx: &mut Option<ResMut<Messages<Sfx>>>,
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
    dt: f32,
) -> bool {
    bullet.life -= dt;
    bullet.anim_time += dt;

    let mut pos = transform.translation.truncate();

    if sticky.stuck_unit.is_none() {
        if sticky.is_wall_stuck() {
            verify_wall_stick(
                grid,
                &mut pos,
                &mut bullet.vel,
                &mut sticky.stuck_left,
                &mut sticky.stuck_right,
                &mut sticky.stuck_up,
                sticky.height_off_ground,
            );
        }
        if !sticky.is_wall_stuck() {
            bullet.vel.y -= SACHEL_GRAVITY * dt;
            let prev = pos;
            let mut next = prev + bullet.vel * dt;
            let half = Vec2::splat(sticky.height_off_ground.max(2.0));

            if collides_solid_centered(grid, Vec2::new(next.x, prev.y), half) {
                bullet.vel.x = -bullet.vel.x * BOUNCE_X;
                next.x = prev.x;
                sticky.sticky_to_units = false;
            }
            if collides_solid_centered(grid, Vec2::new(next.x, next.y), half) {
                if bullet.vel.y < 0.0 {
                    bullet.vel.x *= FRICTION_X;
                    if bullet.vel.y < FLOOR_SETTLE_VY {
                        bullet.vel.y = -bullet.vel.y * BOUNCE_Y;
                    } else {
                        bullet.vel.y = 0.0;
                    }
                } else {
                    bullet.vel.y = -bullet.vel.y * BOUNCE_CEILING_Y;
                }
                next.y = prev.y;
                sticky.sticky_to_units = false;
            }
            pos = next;
        }
        let (rot, flip_x) = sachel_rotation(bullet.vel);
        transform.rotation = rot;
        sprite.flip_x = flip_x;
    }

    transform.translation.x = pos.x;
    transform.translation.y = pos.y;

    // Periodic lit fuse sparks (`spark_particle`) while ticking.
    sticky.spark_timer -= dt;
    if sticky.spark_timer <= 0.0 {
        sticky.spark_timer = 0.18;
        emit_vfx(
            vfx,
            VfxEvent::BarrelSparks {
                pos: pos + Vec2::new(0.0, 2.0),
            },
        );
    }

    let world = grid.world_size();
    let out_of_bounds =
        pos.x < -32.0 || pos.y < -64.0 || pos.x > world.x + 32.0 || pos.y > world.y + 64.0;
    if bullet.life <= 0.0 || out_of_bounds {
        if !out_of_bounds {
            detonate_sachel_pack(commands, booms, sfx, vfx, pos);
        }
        commands.entity(entity).try_despawn();
        return true;
    }
    false
}

/// Steps one `SachelPackTurkey` decoy `Grenade` with exact `SachelPackTurkey.cs`
/// physics (`gravity = 600`, `bounceX = 0.7`, `bounceY = 0.3`, `friction = 0.4`,
/// wall/ceiling stick verification), 4-frame `0.10 s` animation, velocity-arc
/// rotation, and massive `80 px` fiery explosion on expiry.
#[allow(clippy::too_many_arguments)]
pub(crate) fn step_turkey_grenade(
    commands: &mut Commands,
    entity: Entity,
    g: &mut Grenade,
    lure: &mut TurkeyLure,
    tf: &mut Transform,
    sprite: &mut Sprite,
    grid: &TerrainGrid,
    booms: &mut MessageWriter<Explosion>,
    sfx: &mut Option<ResMut<Messages<Sfx>>>,
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
    dt: f32,
) {
    let mut pos = tf.translation.truncate();

    if lure.is_wall_stuck() {
        verify_wall_stick(
            grid,
            &mut pos,
            &mut g.vel,
            &mut lure.stuck_left,
            &mut lure.stuck_right,
            &mut lure.stuck_up,
            lure.height_off_ground,
        );
        g.stuck = lure.is_wall_stuck();
    }
    if !lure.is_wall_stuck() {
        g.vel.y -= SACHEL_GRAVITY * dt;
        let prev = pos;
        let mut next = prev + g.vel * dt;
        let half = Vec2::splat(lure.height_off_ground.max(4.0));

        if collides_solid_centered(grid, Vec2::new(next.x, prev.y), half) {
            g.vel.x = -g.vel.x * BOUNCE_X;
            next.x = prev.x;
        }
        if collides_solid_centered(grid, Vec2::new(next.x, next.y), half) {
            if g.vel.y < 0.0 {
                g.vel.x *= FRICTION_X;
                if g.vel.y < FLOOR_SETTLE_VY {
                    g.vel.y = -g.vel.y * BOUNCE_Y;
                } else {
                    g.vel.y = 0.0;
                }
            } else {
                g.vel.y = -g.vel.y * BOUNCE_CEILING_Y;
            }
            next.y = prev.y;
        }
        pos = next;
    }

    g.life -= dt;
    lure.anim_time += dt;

    // `AnimatedTexture`: 4 frames of 32×32 at `frameRate = 0.10 s`.
    let def = g.def;
    let frame = ((lure.anim_time / TURKEY_FRAME_RATE) as u32) % def.frames.max(1);
    sprite.rect = Some(Rect::new(
        frame as f32 * def.frame_w,
        0.0,
        (frame + 1) as f32 * def.frame_w,
        def.frame_h,
    ));
    tf.rotation = turkey_rotation(g.vel);
    tf.translation.x = pos.x;
    tf.translation.y = pos.y;

    let world = grid.world_size();
    let out = pos.x < -32.0 || pos.y < -64.0 || pos.x > world.x + 32.0 || pos.y > world.y + 64.0;
    if g.life <= 0.0 || out {
        if !out {
            detonate_turkey(commands, booms, sfx, vfx, pos);
        }
        commands.entity(entity).try_despawn();
    }
}

/// Starts MacBrover's shared `BroBase` punch melee (`McBrover` prefab
/// `meleeType = Punch`).
pub(crate) fn start_melee(ctx: &mut BroCtx) -> bool {
    punch::start_punch(ctx, &punch::DEFAULT_PUNCH);
    true
}

/// Steps the punch melee.
pub(crate) fn tick_melee(ctx: &mut BroCtx) {
    punch::tick_punch(ctx, &punch::DEFAULT_PUNCH);
}

/// Applies the punch lunge while the melee runs.
pub(crate) fn run_movement(ctx: &mut BroCtx, run_speed: f32) -> Motion {
    punch::punch_movement(ctx, run_speed);
    Motion::default()
}

/// Body sprite override: punch melee (`row 8`, cols `25..`).
pub(crate) fn body_look(b: &ActiveSpecialBuffs) -> Option<BodyLook> {
    b.punch.active.then(|| BodyLook {
        sheet: None,
        cell: punch::punch_cell(b),
    })
}
