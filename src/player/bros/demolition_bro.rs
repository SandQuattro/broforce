//! **Demolition Bro (`id = 36`)** — exact 1-to-1 parity module for Demolition
//! Bro's remote-detonated bouncing `DemolitionBroBomb` + `BombermanStyleExplosion`
//! cross blast, high-knock front somersault, first-bounce `FreezeBomb` +
//! `FreezeExplosion` flooding cloud, and standard `BroBase` combat knife melee.
//!
//! Sources:
//! - `DemolitionBro.cs:15-34` (`UseFire`: detonate live `currentBomb` on second
//!   press with `gunFrame = 3`, gun cell `(3, 0)`, `fireDelay = 0.65`; otherwise
//!   throw from `(X + 6*dir, Y + 6.5)` with `(100*dir + 0.7*vx, 100 + 0.5*max(vy, 0))`)
//! - `DemolitionBro.cs:36-50` (`FireWeapon`: `gunFrame = 3`, gun cell `(3, 2)`;
//!   ducking on ground `vy = 30`; holding Down otherwise `vy - 300`; one bomb at a time)
//! - `DemolitionBro.cs:59-66` (`SetGunSprite`: shifts `spriteRow += 2` while
//!   `currentBomb != null`)
//! - `DemolitionBro.cs:71-85` (`Knock` / `FrontSomersault`: triggers somersault
//!   cells `(10 + FL % 12, 10)` whenever `yI + |xI| > 250`)
//! - `DemolitionBroBomb.cs:12-68` (`SetRotation` `-xI * dt * 5°`, off-screen
//!   `life = min(life, 0.3)` clamp, bounce puff/SFX, `MakeEffects`: `DamageGround`
//!   + `ExplodeUnits` (`damage = 15`, `range = 16`, `knockSelf = true`, `yI = 300`)
//!   + `BombermanStyleExplosion` at `pos + (0, 1)`)
//! - `SachelPack.cs:209-340, 444-456` (`ApplyGravity` `600`, wall/floor/ceiling
//!   bounce, floor settle `-40`, ceiling bounce `-(bounceYM + 0.1)`)
//! - `BombermanStyleExplosion.cs:12-71` (`BOMBERMAN_CROSS`: origin `damage_ground`
//!   `6` radius `16`, `maxRange = 4`, `0.125 s`/ring, `totalExplosions = 10`, unit
//!   damage `5`, ground damage `3` radius `16`, bonus knock-up `100` within `32 px`,
//!   stopped by solid cells)
//! - `FlashBang.cs:7-21` & `FlashBangExplosion.cs:115-580` (`DemolitionBroFreezeBomb`
//!   prefab `deathOnBounce = 1`, `Shake(0.4)`, `FreezeExplosion` `FREEZE_CLOUD`:
//!   `totalExplosions = 80`, `explosionRate = 0.2`, `freezeUnits = 1` radius `24` /
//!   `2.5 s`, `isScary = 1` panic radius `32`, `DemolitionSpecialSpread` `16×16`
//!   8 frames @ `0.045 s`, `offset.y = +8`)
//! - `DemolitionBro` prefab (`speed = 110`, `_jumpForce = 260`, `fireRate = 0.2`,
//!   `originalSpecialAmmo = 3`, `meleeType = 0` combat knife; `DemolitionBroBomb`
//!   `life = 3`, `damage = 15`, `range = 16`, `projectileSize = 12`, `heightOffGround = 4`,
//!   `bounceXM = 0.75`, `bounceYM = 0.75`, `frictionM = 0.995`, `blastForce = 40`).
//!
//! Out-of-scope original code not ported:
//! - `Map.DisturbWildLife` (`DemolitionBro.cs:31`, `FlashBang.cs:20`, no wildlife entities)
//! - `ScaleProjectileWithPerks` / `ScaleFlashBangExplosionWithPerks` (rogueforce perks)
//! - `DemolitionBro.turkeyProjectile` unused field (`DemolitionBro.cs:5`)

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::parallax::VIEW_HALF_WIDTH;
use crate::terrain::{TerrainGrid, collides_solid_centered};
use crate::vfx::{VfxEvent, emit_vfx};

use super::super::specials::Explosion;
use super::super::{
    Action, ActiveSpecialBuffs, BODY_SIZE, Bullet, GUN_ANIM_STEP, Player, Z_BULLET,
};
use super::flame_wall::{BOMBERMAN_CROSS, WallDir, spawn_flame_wall};
use super::{BodyLook, BroCtx, GunLook, ShotOutcome};

const THROW_OFFSET_X: f32 = 6.0;
const THROW_OFFSET_Y: f32 = 6.5;
const THROW_VX: f32 = 100.0;
const THROW_VY: f32 = 100.0;
const DUCK_THROW_VY: f32 = 30.0;
const AIR_DOWN_VY_DELTA: f32 = 300.0;
const DETONATE_FIRE_DELAY: f32 = 0.65;
const GUN_RECOIL_FRAME: i32 = 3;
const FLIP_FRAME_RATE: f32 = 0.025;
const SOMERSAULT_KNOCK_THRESHOLD: f32 = 250.0;

const BOMB_HEIGHT_OFF_GROUND: f32 = 4.0;
const BOMB_FLOOR_SETTLE_VY: f32 = -40.0;
const BOMB_OFFSCREEN_MAX_LIFE: f32 = 0.3;
const BOMB_VISIBLE_HALF_Y: f32 = 180.0;
pub(crate) const BOMB_SELF_KNOCK_RADIUS: f32 = 32.0;
pub(crate) const BOMB_SELF_KNOCK_Y: f32 = 300.0;
pub(crate) const BOMB_SELF_KNOCK_X: f32 = 140.0;

/// Per-bro runtime state for Demolition Bro (`id = 36`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DemolitionBroState {
    pub bomb: Option<Entity>,
    pub detonate: bool,
    pub fire_delay: f32,
    pub gun_frame: i32,
    pub gun_counter: f32,
    pub flip_frame: Option<i32>,
    pub flip_counter: f32,
}

/// Marker component on Demolition Bro's primary `DemolitionBroBomb` `Bullet`,
/// appended to [`super::BroShotQuery`].
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DemolitionBomb;

/// Marker component on Demolition Bro's `DemolitionBroFreezeBomb` `Grenade`,
/// appended to [`super::BroGrenadeQuery`].
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FreezeBomb;

/// Applies a knock impulse to Demolition Bro (`DemolitionBro.cs:71-85`):
/// triggers `FrontSomersault` whenever `vel.y + |vel.x| > 250`.
pub(crate) fn apply_knock(player: &mut Player, b: &mut ActiveSpecialBuffs, dv: Vec2) {
    player.vel += dv;
    if dv.y > 0.0 {
        player.grounded = false;
        player.ducking = false;
    }
    if player.vel.y + player.vel.x.abs() > SOMERSAULT_KNOCK_THRESHOLD {
        b.demolition_bro.flip_frame = Some(0);
        b.demolition_bro.flip_counter = 0.0;
    }
}

/// Steps Demolition Bro's `fire_delay`, gun recoil (`TestVanDammeAnim.RunGun`),
/// and knock-triggered `FrontSomersault` (`DemolitionBro.cs:71-85`).
pub(crate) fn run_frame(ctx: &mut BroCtx) {
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        let st = &mut b.demolition_bro;
        st.fire_delay = (st.fire_delay - ctx.t).max(0.0);
        if ctx.player.wall_dir == 0 && st.gun_frame > 0 {
            st.gun_counter += ctx.t;
            while st.gun_counter > GUN_ANIM_STEP && st.gun_frame > 0 {
                st.gun_counter -= GUN_ANIM_STEP;
                st.gun_frame -= 1;
            }
        }
        ctx.player.gun_frame = st.gun_frame;
        ctx.player.gun_counter = st.gun_counter;

        if st.flip_frame.is_some() {
            if ctx.player.grounded || ctx.player.wall_dir != 0 || ctx.player.on_ladder {
                st.flip_frame = None;
                st.flip_counter = 0.0;
            } else {
                st.flip_counter += ctx.t;
                while st.flip_counter >= FLIP_FRAME_RATE {
                    st.flip_counter -= FLIP_FRAME_RATE;
                    if let Some(fl) = st.flip_frame.as_mut() {
                        *fl += 1;
                    }
                }
            }
        }
    }
}

/// Handles Demolition Bro's throw / remote-detonate primary (`DemolitionBro.cs:15-50`).
pub(crate) fn run_primary(ctx: &mut BroCtx) -> bool {
    let knife_busy = ctx
        .fb
        .buffs
        .as_deref()
        .is_some_and(|b| b.rambro_knife_active);
    let can_fire = !ctx.player.on_ladder
        && ctx.player.wall_dir == 0
        && !ctx.player.using_special
        && !knife_busy;
    let fresh_press =
        can_fire && (ctx.input.fire_just_pressed || (ctx.input.fire_held && !ctx.player.was_fire));
    if !fresh_press {
        return true;
    }

    let (ready, has_bomb) = ctx
        .fb
        .buffs
        .as_deref()
        .map(|b| {
            (
                b.demolition_bro.fire_delay <= 0.0,
                b.demolition_bro.bomb.is_some(),
            )
        })
        .unwrap_or((true, false));
    if !ready {
        return true;
    }

    if has_bomb {
        // Second press while the bomb lives: detonate, gun cell `(3, 0)`,
        // `fireDelay = 0.65` (`DemolitionBro.cs:19-25`).
        if let Some(b) = ctx.fb.buffs.as_deref_mut() {
            b.demolition_bro.detonate = true;
            b.demolition_bro.gun_frame = GUN_RECOIL_FRAME;
            b.demolition_bro.gun_counter = 0.0;
            b.demolition_bro.fire_delay = DETONATE_FIRE_DELAY;
        }
        ctx.player.gun_frame = GUN_RECOIL_FRAME;
        ctx.player.gun_counter = 0.0;
        emit_sfx(&mut ctx.fb.sfx, Sfx::TargetBeep);
        return true;
    }

    // First press: throw one `DemolitionBroBomb` (`DemolitionBro.cs:28-50`).
    let dir = if ctx.player.facing < 0.0 { -1.0 } else { 1.0 };
    let origin = ctx.pos + Vec2::new(THROW_OFFSET_X * dir, THROW_OFFSET_Y);
    let vx = THROW_VX * dir + ctx.player.vel.x * 0.7;
    let vy_base = THROW_VY
        + if ctx.player.vel.y > 0.0 {
            ctx.player.vel.y * 0.5
        } else {
            0.0
        };
    let down = ctx.input.move_y < 0.0;
    let vy = if down && ctx.player.grounded && ctx.player.ducking {
        DUCK_THROW_VY
    } else if down {
        vy_base - AIR_DOWN_VY_DELTA
    } else {
        vy_base
    };

    let pdef = ctx.def.projectile;
    let bomb_entity = ctx
        .commands
        .spawn((
            Bullet {
                vel: Vec2::new(vx, vy),
                life: pdef.life,
                anim_time: 0.0,
                def: pdef,
                pierce_left: 1,
                hit_cooldown: 1.0,
            },
            DemolitionBomb,
            Sprite {
                image: ctx
                    .sprites
                    .projectile
                    .clone()
                    .unwrap_or_else(|| ctx.sprites.grenade.clone()),
                rect: Some(Rect::new(0.0, 0.0, pdef.frame_w, pdef.frame_h)),
                custom_size: Some(Vec2::new(pdef.draw_w, pdef.draw_h)),
                flip_x: dir < 0.0,
                ..default()
            },
            Transform::from_xyz(origin.x, origin.y, Z_BULLET),
        ))
        .id();

    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.demolition_bro.bomb = Some(bomb_entity);
        b.demolition_bro.detonate = false;
        b.demolition_bro.gun_frame = GUN_RECOIL_FRAME;
        b.demolition_bro.gun_counter = 0.0;
    }
    ctx.player.gun_frame = GUN_RECOIL_FRAME;
    ctx.player.gun_counter = 0.0;
    emit_sfx(&mut ctx.fb.sfx, Sfx::Melee);
    emit_vfx(
        &mut ctx.fb.vfx,
        VfxEvent::MuzzleFlash {
            pos: origin,
            facing: dir,
        },
    );
    true
}

/// Body sprite override: knock-triggered front somersault `(10 + FL % 12, 10)`
/// (`DemolitionBro.cs:71-85`).
pub(crate) fn body_look(b: &ActiveSpecialBuffs, player: &Player) -> Option<BodyLook> {
    if let Some(fl) = b.demolition_bro.flip_frame
        && !player.grounded
        && player.wall_dir == 0
        && !player.on_ladder
    {
        return Some(BodyLook {
            sheet: None,
            cell: (10 + (fl.max(0) as usize) % 12, 10),
        });
    }
    None
}

/// Gun sprite override: hidden during knife melee (C5), special throw,
/// somersault, ladder, and wall climb/drag; shifts every gun row down by `+2`
/// while the bomb lives (`DemolitionBro.cs:23, 39, 59-66`).
pub(crate) fn gun_look(b: &ActiveSpecialBuffs, player: &Player) -> GunLook {
    let flipping = b.demolition_bro.flip_frame.is_some() && !player.grounded;
    let hidden = b.rambro_knife_active
        || player.using_special
        || flipping
        || player.on_ladder
        || player.wall_dir != 0;
    let bomb_out = b.demolition_bro.bomb.is_some() && !b.demolition_bro.detonate;
    let row_shift = if bomb_out { 2 } else { 0 };
    let (col, base_row) = if b.demolition_bro.gun_frame > 0 {
        (b.demolition_bro.gun_frame.clamp(0, 3) as usize, 0)
    } else if player.action == Action::DuckRun {
        (8 + (player.frame.max(0) % 8) as usize, 1)
    } else if player.action == Action::Run {
        ((player.frame.max(0) % 8) as usize, 1)
    } else {
        (0, 0)
    };
    GunLook {
        sheet: None,
        cell: (col, base_row + row_shift),
        size: Vec2::splat(BODY_SIZE),
        offset: Vec2::ZERO,
        hidden,
    }
}

/// Clears transient Demolition Bro state on death.
pub(crate) fn run_dead(ctx: &mut BroCtx) {
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.demolition_bro = DemolitionBroState::default();
    }
    ctx.player.using_special = false;
    ctx.player.special_thrown = false;
}

/// Steps one [`DemolitionBomb`] `Bullet` in `update_bullets`
/// (`DemolitionBroBomb.cs:12-68`, `SachelPack.cs:209-340`): gravity `600`,
/// bounce `0.75`, friction `0.995`, rotation `-vx * dt * 5°`, off-screen fuse
/// clamp `<= 0.3 s`, and detonation via `Explosion(15, 16)` + `BOMBERMAN_CROSS`.
///
/// Returns `(ShotOutcome, Option<Vec2>)` where `Some(pos)` signals an actual
/// detonation position for self-knock handling (`DemolitionBroBomb.cs:59`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn step_bomb(
    commands: &mut Commands,
    bullet: &mut Bullet,
    transform: &mut Transform,
    grid: &TerrainGrid,
    world_size: Vec2,
    view_center: Option<Vec2>,
    detonate_now: bool,
    booms: &mut MessageWriter<Explosion>,
    sfx: &mut Option<ResMut<Messages<Sfx>>>,
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
    dt: f32,
) -> (ShotOutcome, Option<Vec2>) {
    // Keep `hit_cooldown > 0` so `resolve_doodad_hits` never consumes the
    // bouncing bomb on Mook contact before remote detonation or fuse expiry.
    bullet.hit_cooldown = 1.0;

    let def = bullet.def;
    let prev = transform.translation.truncate();

    if detonate_now {
        detonate_bomb(commands, prev, def, booms, sfx);
        return (ShotOutcome::Despawn, Some(prev));
    }

    // Preserve the exact launch velocity on the spawn frame until the next
    // simulation step (matching Unity's `Instantiate` + `Fire` lifecycle).
    if bullet.anim_time == 0.0 {
        bullet.anim_time = 1e-6;
        return (ShotOutcome::Keep, None);
    }

    bullet.anim_time += dt;
    bullet.vel.y -= def.gravity * dt;
    let mut next = prev + bullet.vel * dt;

    let half = Vec2::splat(BOMB_HEIGHT_OFF_GROUND);
    if collides_solid_centered(grid, Vec2::new(next.x, prev.y), half) {
        bullet.vel.x = -bullet.vel.x * def.bounce_x;
        next.x = prev.x;
        emit_bounce_fx(next, bullet.vel, bullet.vel.x.abs(), sfx, vfx);
    }
    if collides_solid_centered(grid, Vec2::new(next.x, next.y), half) {
        if bullet.vel.y < 0.0 {
            bullet.vel.x *= def.friction;
            if bullet.vel.y < BOMB_FLOOR_SETTLE_VY {
                bullet.vel.y = -bullet.vel.y * def.bounce_y;
                emit_bounce_fx(next, bullet.vel, bullet.vel.y.abs(), sfx, vfx);
            } else {
                bullet.vel.y = 0.0;
            }
        } else {
            bullet.vel.y = -bullet.vel.y * (def.bounce_y + 0.1);
            emit_bounce_fx(next, bullet.vel, bullet.vel.y.abs(), sfx, vfx);
        }
        next.y = prev.y;
    }

    // `DemolitionBroBomb.Update` (`DemolitionBroBomb.cs:21`): off screen, life
    // is clamped to at most `0.3 s`.
    if bullet.life > BOMB_OFFSCREEN_MAX_LIFE
        && let Some(cam) = view_center
        && ((next.x - cam.x).abs() > VIEW_HALF_WIDTH + 32.0
            || (next.y - cam.y).abs() > BOMB_VISIBLE_HALF_Y)
    {
        bullet.life = BOMB_OFFSCREEN_MAX_LIFE;
    }

    bullet.life -= dt;
    let out = next.x < -32.0
        || next.y < -64.0
        || next.x > world_size.x + 32.0
        || next.y > world_size.y + 64.0;
    if bullet.life <= 0.0 || out {
        if bullet.life <= 0.0 && !out {
            detonate_bomb(commands, next, def, booms, sfx);
            return (ShotOutcome::Despawn, Some(next));
        }
        return (ShotOutcome::Despawn, None);
    }

    // `DemolitionBroBomb.SetRotation` (`DemolitionBroBomb.cs:14`).
    transform.translation.x = next.x;
    transform.translation.y = next.y;
    transform.rotate_z((-bullet.vel.x * dt * 5.0).to_radians());

    (ShotOutcome::Keep, None)
}

fn emit_bounce_fx(
    pos: Vec2,
    vel: Vec2,
    bounce_vel: f32,
    sfx: &mut Option<ResMut<Messages<Sfx>>>,
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
) {
    emit_vfx(vfx, VfxEvent::WhitePop { pos });
    if bounce_vel > 10.0 && vel.x.abs() + vel.y.abs() > 33.0 {
        emit_sfx(sfx, Sfx::TileBreakStone);
    }
}

fn detonate_bomb(
    commands: &mut Commands,
    pos: Vec2,
    def: crate::assets::bro_defs::ProjectileDef,
    booms: &mut MessageWriter<Explosion>,
    sfx: &mut Option<ResMut<Messages<Sfx>>>,
) {
    // `DemolitionBroBomb.MakeEffects` (`DemolitionBroBomb.cs:53-68`):
    // initial 16 px / 15 dmg blast + `BombermanStyleExplosion` cross at `pos + (0, 1)`.
    booms.write(Explosion {
        pos,
        radius: def.explode_range.max(16.0),
        damage: def.damage.max(15),
    });
    spawn_flame_wall(
        commands,
        &BOMBERMAN_CROSS,
        pos + Vec2::new(0.0, 1.0),
        WallDir::Any,
    );
    emit_sfx(sfx, Sfx::Explosion);
}
