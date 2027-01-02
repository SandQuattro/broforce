//! **Col. James Broddock (`id = 21`)** — exact 1-to-1 parity module for
//! Broddock's cookable primary `GrenadePrimaryFire` launcher, overcook
//! grenade-jump front somersault, FL0 `GrenadeCluster` special on the primary
//! arc, death-while-cooking drop, and `NorrisBro` ChuckKick roundhouse melee.
//!
//! Sources:
//! - `ColJamesBrodock.cs:6-23` (fields, `cookGrenadeMaxTime = 1.5`)
//! - `ColJamesBrodock.cs:31-82` (`PressSpecial`, `UseSpecial`, `AnimateSpecial`:
//!   FL0 `UseSpecial` throws `specialGrenade` on the primary arc, `SpecialAmmo--`,
//!   `PlayAttackSound(0.4)`, gun cells `(5 - FL, 0)` at `0.0334 s`, ends at FL5)
//! - `ColJamesBrodock.cs:84-110` (`UseFire`: stop cooking, restore base gun
//!   sheet, ducking + Down `(X + 6*dir, Y + 7)` / `(60*dir + 0.45*vx, 25 + 0.3*max(vy, 0))`,
//!   standing/air `(X + 6*dir, Y + 10)` / `(200*dir + 0.45*vx, 95 + 0.3*max(vy, 0))`,
//!   `PlayAttackSound(0.4)`)
//! - `ColJamesBrodock.cs:121-172` (`StartFiring`: `fireDelay = 0.37`, start
//!   cooking with `gunCookingMaterial` + pin sound; `RunFiring`: rumble at
//!   `1.0 s`, overcook at `1.5 s` -> grounded jump, `vy *= 0.33` if falling,
//!   `vy += 60`, `FrontSomersault`, `UseFire`; `ReleaseFire` -> `UseFire`)
//! - `ColJamesBrodock.cs:174-194` (`FireWeapon`: `gunFrame = 5`, muzzle flash
//!   at `(x + 1, y + 1)`, fuse scale `1 - cook_time / 1.5` when `cook_time > 0.15`;
//!   `Death`: throws cooking grenade once)
//! - `ColJamesBrodock.cs:196-226` (`FrontSomersault`, `AnimateActualJumpingFrames`:
//!   `DeactivateGun`, somersault cells `(10 + FL % 12, 10)` at `0.025 s`; `Land`
//!   and wall climb/drag cancel)
//! - `GrenadePrimaryFire.cs:15-106` (`Launch` crush inside wall dmg 16; `Death`
//!   radius 40 / dmg 15; `RunWarnings` flicker `0.133 s` / `0.0667 s`, Mook
//!   panic `28 px` when `life < 0.5`)
//! - `Grenade.cs:197-205, 300-350` (`ReduceLife` floor `0.01`, wall/floor
//!   bounce `x *= -0.6`, `y *= -0.4`, `x *= 0.8 * frictionM`)
//! - `GrenadeCluster.cs:6-41` (`wavesOfClusters = 3`, `waveDelay = 0.2`,
//!   `forceM = 0.5` growing `× 1.6`, 3 `Shrapnel` children per wave)
//! - `Shrapnel.cs:204` (`life = (2 + r) * lifeM`, `lifeM = 0.5` -> `1.0..=1.5 s`)
//! - `NorrisBro.cs:9-192` (`ChuckKick` roundhouse kick melee via `brodell`)
//! - `ColJamesBrodock` prefab (`shootGrenadeSpeedX = 200`,
//!   `shootGrenadeSpeedY = 95`, `fireRate = 0.1`, `originalSpecialAmmo = 3`,
//!   `meleeType = 6`, `primaryGrenade` `GrenadePrimaryFire` damage `15` /
//!   range `40` / `lifeM = 0.5` / `frictionM = 0.6`, `specialGrenade`
//!   `GrenadeCluster` damage `25` / range `35` / `wavesOfClusters = 3` /
//!   `waveDelay = 0.2`, `gunCookingMaterial` -> `Col James Broddock gun_anim_cooking`)
//!
//! Out-of-scope original code not ported:
//! - `Map.DisturbWildLife` (`ColJamesBrodock.cs:110`, no wildlife entities)
//! - `HeroController.FlashSpecialAmmo` (`ColJamesBrodock.cs:59`, no HUD flash)
//! - `hasBeenCoverInAcid` guard (`ColJamesBrodock.cs:33`, no alien acid status)
//! - `Fart` somersault hook (`ColJamesBrodock.cs:228-235`, no emote/fart input)
//! - `GrenadePrimaryFire.HitProjectiles` (`GrenadePrimaryFire.cs:115-122`)

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::footsteps::{Move, Walker, emit_tread};
use crate::input::PlayerInput;
use crate::terrain::{TerrainGrid, collides_solid_centered};
use crate::vfx::{VfxEvent, emit_vfx};

use super::super::movement::body_frame_with_flags;
use super::super::specials::{
    ClusterChild, ClusterWaves, Explosion, Grenade, GrenadeBlast, blow_up_grenade,
};
use super::super::{
    Action, ActiveSpecialBuffs, BODY_SIZE, Bullet, ChuckKickStance, GUN_ANIM_STEP, Player, Z_BULLET,
};
use super::{BodyLook, BroCtx, GunLook, Motion, ShotOutcome, brodell, damage_ground_range};

/// Index into `PlayerSprites.extra` for `Col James Broddock gun_anim_cooking`
/// (`bros/21_gun_cooking.rgba`, C5).
pub(crate) const EXTRA_COOKING: usize = 0;

const SHOOT_GRENADE_SPEED_X: f32 = 200.0;
const SHOOT_GRENADE_SPEED_Y: f32 = 95.0;
const DUCK_GRENADE_SPEED_X: f32 = SHOOT_GRENADE_SPEED_X * 0.3; // 60.0
const DUCK_GRENADE_SPEED_Y: f32 = 25.0;
const FIRE_DELAY: f32 = 0.37;
const COOK_MAX_TIME: f32 = 1.5;
const COOK_RUMBLE_TIME: f32 = COOK_MAX_TIME - 0.5; // 1.0
const COOK_SHORTEN_MIN: f32 = 0.15;
const PRIMARY_LIFE_M: f32 = 0.5;
const MIN_REDUCED_LIFE: f32 = 0.01;
const OVERCOOK_FALL_DAMP: f32 = 0.33;
const OVERCOOK_VY_BOOST: f32 = 60.0;
const GUN_RECOIL_FRAME: i32 = 5;
const SPECIAL_FRAME_RATE: f32 = 0.0334;
const SPECIAL_FRAMES: i32 = 5;
const CLUSTER_FUSE: f32 = 2.0; // Shrapnel.Launch: 2.5 * lifeM (0.8)
const FLIP_FRAME_RATE: f32 = 0.025;
const WALL_CRUSH_DAMAGE: i32 = 16;
/// `yI` of `Map.ExplodeUnits` in `GrenadePrimaryFire.Death`.
const PRIMARY_LIFT: f32 = 300.0;

/// Per-bro runtime state for Col. James Broddock (`id = 21`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BroddockState {
    pub cooking: bool,
    pub cook_time: f32,
    pub rumbled: bool,
    pub fire_delay: f32,
    pub gun_frame: i32,
    pub gun_counter: f32,
    pub special_frame: Option<i32>,
    pub special_counter: f32,
    pub flip_frame: Option<i32>,
    pub flip_counter: f32,
}

/// Marker component on Broddock's primary `GrenadePrimaryFire` `Bullet`
/// (`ColJamesBrodock.cs:183`, `GrenadePrimaryFire.cs`), appended to
/// [`super::BroShotQuery`].
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CookedGrenade;

fn next_unit(rng: &mut u32) -> f32 {
    *rng = rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    ((*rng >> 8) as f32) / ((1u32 << 24) as f32)
}

/// Computes Broddock's shared primary and special launch point and velocity
/// (`ColJamesBrodock.cs:46-54, 96-103`, prefab `shootGrenadeSpeedX = 200`,
/// `shootGrenadeSpeedY = 95`).
pub(crate) fn throw_arc(player: &Player, input: &PlayerInput, pos: Vec2) -> (Vec2, Vec2) {
    let dir = if player.facing < 0.0 { -1.0 } else { 1.0 };
    let up_vy = if player.vel.y > 0.0 {
        player.vel.y * 0.3
    } else {
        0.0
    };
    if player.ducking && input.move_y < 0.0 {
        (
            Vec2::new(pos.x + 6.0 * dir, pos.y + 7.0),
            Vec2::new(
                DUCK_GRENADE_SPEED_X * dir + player.vel.x * 0.45,
                DUCK_GRENADE_SPEED_Y + up_vy,
            ),
        )
    } else {
        (
            Vec2::new(pos.x + 6.0 * dir, pos.y + 10.0),
            Vec2::new(
                SHOOT_GRENADE_SPEED_X * dir + player.vel.x * 0.45,
                SHOOT_GRENADE_SPEED_Y + up_vy,
            ),
        )
    }
}

/// Executes `ColJamesBrodock.UseFire` + `FireWeapon` (`ColJamesBrodock.cs:84-110, 174-185`):
/// stops cooking, spawns a `CookedGrenade` `Bullet` with the cooked fuse,
/// crushes overlapping spawn wall (`GrenadePrimaryFire.cs:17-20`), and emits
/// muzzle flash + cannon SFX.
fn use_fire(ctx: &mut BroCtx) {
    let mut recoil = GUN_RECOIL_FRAME;
    let cook_time = if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        if b.ride.is_some() {
            recoil = 3;
        }
        let ct = b.broddock.cook_time;
        b.broddock.cooking = false;
        b.broddock.rumbled = false;
        b.broddock.cook_time = 0.0;
        b.broddock.gun_frame = recoil;
        b.broddock.gun_counter = 0.0;
        ct
    } else {
        0.0
    };
    ctx.player.gun_frame = recoil;
    ctx.player.gun_counter = 0.0;

    let (origin, vel) = throw_arc(ctx.player, ctx.input, ctx.pos);
    let pdef = ctx.def.projectile;

    // `GrenadePrimaryFire.Launch` (`GrenadePrimaryFire.cs:17-20`): crush wall if spawned inside.
    let wall_r = pdef.size + 1.0;
    if collides_solid_centered(ctx.grid, origin, Vec2::splat(wall_r)) {
        damage_ground_range(ctx.grid, ctx.fb, origin, wall_r, WALL_CRUSH_DAMAGE);
    }

    // `Shrapnel.Launch` (`Shrapnel.cs:204`): `life = (2 + r) * lifeM (0.5)`,
    // shortened by `Grenade.ReduceLife` (`Grenade.cs:197-205`) when `cook_time > 0.15`.
    let base_fuse = (2.0 + next_unit(ctx.rng)) * PRIMARY_LIFE_M;
    let fuse = if cook_time > COOK_SHORTEN_MIN {
        let life_m = 1.0 - cook_time / COOK_MAX_TIME;
        (base_fuse * life_m).max(MIN_REDUCED_LIFE)
    } else {
        base_fuse
    };

    let dir = if ctx.player.facing < 0.0 { -1.0 } else { 1.0 };
    ctx.commands.spawn((
        Bullet {
            vel,
            life: fuse,
            anim_time: 0.0,
            def: pdef,
            pierce_left: 1,
            hit_cooldown: 1.0,
        },
        CookedGrenade,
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
    ));

    emit_sfx(&mut ctx.fb.sfx, Sfx::Cannon);
    emit_vfx(
        &mut ctx.fb.vfx,
        VfxEvent::MuzzleFlash {
            pos: origin + Vec2::new(1.0, 1.0),
            facing: dir,
        },
    );
}

/// Steps Broddock's gun recoil animation (`TestVanDammeAnim.RunGun`) and
/// overcook front somersault (`ColJamesBrodock.cs:196-226`).
pub(crate) fn run_frame(ctx: &mut BroCtx) {
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        let st = &mut b.broddock;
        if ctx.player.wall_dir == 0 && st.gun_frame > 0 && st.special_frame.is_none() {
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

/// Applies shared `NorrisBro` ChuckKick movement while kicking (`NorrisBro.cs:35-65`).
pub(crate) fn run_movement(ctx: &mut BroCtx, run_speed: f32) -> Motion {
    if let Some(b) = ctx.fb.buffs.as_deref_mut()
        && b.brodell_kick_active
    {
        if b.brodell_kick_stance == ChuckKickStance::Standing {
            ctx.player.vel.x = 0.0;
        }
        brodell::apply_roundhouse_movement(ctx.player, b, run_speed);
    }
    Motion::default()
}

/// Handles Broddock's cookable primary grenade launcher (`ColJamesBrodock.cs:121-172`):
/// press with `fire_delay <= 0` starts cooking (`0.37 s` delay + cooking gun
/// sheet), release throws with shortened fuse, `1.0 s` rumbles, and `1.5 s`
/// overcooks with a jump/boost + front somersault + automatic throw.
pub(crate) fn run_primary(ctx: &mut BroCtx) -> bool {
    let kick_busy = ctx
        .fb
        .buffs
        .as_deref()
        .is_some_and(|b| b.brodell_kick_active);
    let special_busy = ctx
        .fb
        .buffs
        .as_deref()
        .is_some_and(|b| b.broddock.special_frame.is_some());
    let can_fire = !ctx.player.using_special && !special_busy && !kick_busy;

    let fire_held = can_fire && ctx.input.fire_held;
    let fire_pressed =
        can_fire && (ctx.input.fire_just_pressed || (ctx.input.fire_held && !ctx.player.was_fire));

    // `ColJamesBrodock.StartFiring` (`ColJamesBrodock.cs:121-131`).
    let mut started_cooking = false;
    if fire_pressed
        && let Some(b) = ctx.fb.buffs.as_deref_mut()
        && !b.broddock.cooking
        && b.broddock.fire_delay <= 0.0
    {
        b.broddock.fire_delay = FIRE_DELAY;
        b.broddock.cooking = true;
        b.broddock.cook_time = 0.0;
        b.broddock.rumbled = false;
        started_cooking = true;
    }
    if started_cooking {
        emit_sfx(&mut ctx.fb.sfx, Sfx::Reload);
    }

    // `ColJamesBrodock.ReleaseFire` (`ColJamesBrodock.cs:165-172`): releasing
    // Fire while cooking throws the grenade immediately before ticking `cook_time`.
    let cooking_now = ctx.fb.buffs.as_deref().is_some_and(|b| b.broddock.cooking);
    if cooking_now && !fire_held {
        use_fire(ctx);
    }

    // `ColJamesBrodock.RunFiring` (`ColJamesBrodock.cs:133-163`).
    let mut emit_rumble = false;
    let mut overcooked = false;
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        let st = &mut b.broddock;
        if st.cooking {
            st.cook_time += ctx.t;
            if !st.rumbled && st.cook_time > COOK_RUMBLE_TIME {
                st.rumbled = true;
                emit_rumble = true;
            }
            if st.cook_time >= COOK_MAX_TIME {
                overcooked = true;
            }
        }
        st.fire_delay = (st.fire_delay - ctx.t).max(0.0);
    }

    if emit_rumble {
        emit_sfx(&mut ctx.fb.sfx, Sfx::TargetBeep);
    }

    if overcooked {
        let alive = ctx.life.as_deref().is_none_or(|l| !l.dead);
        if ctx.player.grounded && alive {
            ctx.player.vel.y = ctx.def.jump_force;
            ctx.player.grounded = false;
            ctx.player.ducking = false;
            ctx.player.coyote = 0.0;
            ctx.player.jump_hold = 0.0;
            let who = Walker::Hero(ctx.fb.slot());
            emit_tread(&mut ctx.fb.treads, who, Move::Jump, ctx.pos);
        }
        if !ctx.player.grounded {
            if ctx.player.vel.y < 0.0 {
                ctx.player.vel.y *= OVERCOOK_FALL_DAMP;
            }
            ctx.player.vel.y += OVERCOOK_VY_BOOST;
            if let Some(b) = ctx.fb.buffs.as_deref_mut() {
                b.broddock.flip_frame = Some(0);
                b.broddock.flip_counter = 0.0;
            }
        }
        use_fire(ctx);
    }

    true
}

/// Steps Broddock's `GrenadeCluster` special (`ColJamesBrodock.cs:31-82`):
/// throws on FL0 using [`throw_arc`] with 3-wave `Shrapnel` [`ClusterWaves`],
/// animates gun cells `(5 - FL, 0)` at `0.0334 s`, and ends at FL5.
pub(crate) fn run_special(ctx: &mut BroCtx) -> bool {
    let active = ctx
        .fb
        .buffs
        .as_deref()
        .is_some_and(|b| b.broddock.special_frame.is_some());

    if !active {
        if !ctx.player.using_special {
            return true;
        }
        let kick_busy = ctx
            .fb
            .buffs
            .as_deref()
            .is_some_and(|b| b.brodell_kick_active);
        if ctx.player.special_ammo == 0 || kick_busy {
            ctx.player.using_special = false;
            ctx.player.special_thrown = false;
            return true;
        }
        if let Some(b) = ctx.fb.buffs.as_deref_mut() {
            b.broddock.special_frame = Some(0);
            b.broddock.special_counter = 0.0;
            b.broddock.gun_frame = GUN_RECOIL_FRAME;
            b.broddock.gun_counter = 0.0;
        }
        ctx.player.gun_frame = GUN_RECOIL_FRAME;
        ctx.player.gun_counter = 0.0;
        ctx.player.special_thrown = true;
        ctx.player.special_ammo = ctx.player.special_ammo.saturating_sub(1);

        let dir = if ctx.player.facing < 0.0 { -1.0 } else { 1.0 };
        let (origin, vel) = throw_arc(ctx.player, ctx.input, ctx.pos);
        let sdef = ctx.def.special;
        let simage = ctx
            .sprites
            .special
            .clone()
            .unwrap_or_else(|| ctx.sprites.grenade.clone());
        ctx.commands.spawn((
            Grenade {
                vel,
                life: CLUSTER_FUSE,
                spin: (-dir * 260.0_f32).to_radians(),
                def: sdef,
                stuck: false,
            },
            ctx.fb.slot(),
            ClusterWaves {
                left: 3,
                delay: 0.2,
                force_m: 0.5,
                child: ClusterChild::Shrapnel,
            },
            Sprite {
                image: simage,
                rect: Some(Rect::new(0.0, 0.0, sdef.frame_w, sdef.frame_h)),
                custom_size: Some(Vec2::new(sdef.draw_w, sdef.draw_h)),
                ..default()
            },
            Transform::from_xyz(origin.x, origin.y, Z_BULLET - 0.2),
        ));
        emit_sfx(&mut ctx.fb.sfx, Sfx::Cannon);
        emit_vfx(
            &mut ctx.fb.vfx,
            VfxEvent::MuzzleFlash {
                pos: origin + Vec2::new(1.0, 1.0),
                facing: dir,
            },
        );
        return true;
    }

    let mut finished = false;
    if let Some(b) = ctx.fb.buffs.as_deref_mut()
        && let Some(mut fl) = b.broddock.special_frame
    {
        b.broddock.special_counter += ctx.t;
        while b.broddock.special_counter >= SPECIAL_FRAME_RATE {
            b.broddock.special_counter -= SPECIAL_FRAME_RATE;
            fl += 1;
            if fl >= SPECIAL_FRAMES {
                b.broddock.special_frame = None;
                b.broddock.special_counter = 0.0;
                b.broddock.gun_frame = 0;
                b.broddock.gun_counter = 0.0;
                finished = true;
                break;
            }
            b.broddock.special_frame = Some(fl);
            b.broddock.gun_frame = (SPECIAL_FRAMES - fl).max(0);
        }
    }

    if finished {
        ctx.player.gun_frame = 0;
        ctx.player.gun_counter = 0.0;
        ctx.player.using_special = false;
        ctx.player.special_thrown = false;
        ctx.player.frame = 0;
        ctx.player.frame_counter = 0.0;
    }
    true
}

/// Starts Broddock's `NorrisBro` ChuckKick roundhouse melee (`NorrisBro.cs:9-33`).
pub(crate) fn start_melee(ctx: &mut BroCtx) -> bool {
    brodell::start_roundhouse_kick(ctx.player, ctx.input, ctx.fb);
    true
}

/// Steps Broddock's `NorrisBro` ChuckKick melee (`NorrisBro.cs:67-192`).
pub(crate) fn tick_melee(ctx: &mut BroCtx) {
    brodell::tick_roundhouse_kick(
        ctx.commands,
        ctx.player,
        ctx.grid,
        ctx.fb,
        ctx.input,
        ctx.pos,
        ctx.t,
    );
}

/// Body sprite override: ChuckKick roundhouse frames (`brodell::roundhouse_body_frame`),
/// overcook front somersault `(10 + FL % 12, 10)` (`ColJamesBrodock.cs:217`),
/// or normal body stance during launcher special (`ColJamesBrodock.cs:66-82`).
pub(crate) fn body_look(b: &ActiveSpecialBuffs, player: &Player) -> Option<BodyLook> {
    if b.brodell_kick_active {
        return Some(BodyLook {
            sheet: None,
            cell: brodell::roundhouse_body_frame(b),
        });
    }
    if let Some(fl) = b.broddock.flip_frame
        && !player.grounded
        && player.wall_dir == 0
        && !player.on_ladder
    {
        return Some(BodyLook {
            sheet: None,
            cell: (10 + (fl.max(0) as usize) % 12, 10),
        });
    }
    if b.broddock.special_frame.is_some() {
        return Some(BodyLook {
            sheet: None,
            cell: body_frame_with_flags(player.action, player.frame, player.vel, true),
        });
    }
    None
}

/// Gun sprite override: hidden during ChuckKick melee, overcook somersault,
/// ladder, and wall climb/drag (C5); swaps to `EXTRA_COOKING` while cooking;
/// shows `(5 - FL, 0)` during special (`ColJamesBrodock.cs:69-71`).
pub(crate) fn gun_look(b: &ActiveSpecialBuffs, player: &Player) -> GunLook {
    let flipping = b.broddock.flip_frame.is_some() && !player.grounded;
    let hidden = b.brodell_kick_active || flipping || player.on_ladder || player.wall_dir != 0;
    let (sheet, cell) = if let Some(fl) = b.broddock.special_frame {
        (None, ((SPECIAL_FRAMES - fl).clamp(0, 5) as usize, 0))
    } else {
        let sheet = if b.broddock.cooking {
            Some(EXTRA_COOKING)
        } else {
            None
        };
        let cell = if b.broddock.gun_frame > 0 {
            (b.broddock.gun_frame.clamp(0, 7) as usize, 0)
        } else if player.action == Action::DuckRun {
            (8 + (player.frame.max(0) % 8) as usize, 1)
        } else if player.action.is_run() {
            ((player.frame.max(0) % 8) as usize, 1)
        } else {
            (0, 0)
        };
        (sheet, cell)
    };
    GunLook {
        sheet,
        cell,
        size: Vec2::splat(BODY_SIZE),
        offset: Vec2::ZERO,
        hidden,
    }
}

/// Throws any currently cooking grenade once on death (`ColJamesBrodock.cs:187-194`),
/// then clears transient Broddock and ChuckKick state.
pub(crate) fn run_dead(ctx: &mut BroCtx) {
    let was_cooking = ctx.fb.buffs.as_deref().is_some_and(|b| b.broddock.cooking);
    if was_cooking {
        use_fire(ctx);
    }
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.broddock = BroddockState::default();
        brodell::cancel_roundhouse_kick(b);
    }
    ctx.player.using_special = false;
    ctx.player.special_thrown = false;
}

/// Steps one [`CookedGrenade`] `Bullet` in `update_bullets` (`GrenadePrimaryFire.cs`
/// and `Grenade.cs`): gravity `600 px/s²`, wall/floor bounce (`x *= -0.6`,
/// `y *= -0.4`, `x *= 0.8 * friction`), red warning flicker, Mook panic flag
/// when `life < 0.5`, and `Explosion` detonation (`radius = 40`, `damage = 15`)
/// when its fuse expires.
#[allow(clippy::too_many_arguments)]
pub(crate) fn step_cooked_grenade(
    bullet: &mut Bullet,
    transform: &mut Transform,
    sprite: &mut Sprite,
    grid: &TerrainGrid,
    world_size: Vec2,
    booms: &mut MessageWriter<Explosion>,
    grenades: &mut Option<ResMut<Messages<GrenadeBlast>>>,
    sfx: &mut Option<ResMut<Messages<Sfx>>>,
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
    dt: f32,
) -> (ShotOutcome, bool) {
    // Keep `hit_cooldown > 0` so `resolve_doodad_hits` never consumes the
    // cooked grenade on Mook contact before its fuse expires.
    bullet.hit_cooldown = 1.0;

    // Skip physics on the spawn frame so the freshly thrown grenade keeps its
    // exact launch velocity and fuse until the next simulation step (matching
    // Unity's `Instantiate` + `Launch` lifecycle).
    if bullet.anim_time == 0.0 {
        bullet.anim_time = 1e-6;
        return (ShotOutcome::Keep, false);
    }

    let def = bullet.def;
    let prev = transform.translation.truncate();
    bullet.anim_time += dt;
    bullet.vel.y -= def.gravity * dt;
    let mut next = prev + bullet.vel * dt;

    let half = Vec2::splat(def.size.max(3.0));
    if collides_solid_centered(grid, Vec2::new(next.x, prev.y), half) {
        bullet.vel.y *= 0.8;
        bullet.vel.x *= -def.bounce_x;
        next.x = prev.x;
    }
    if collides_solid_centered(grid, Vec2::new(next.x, next.y), half) {
        if bullet.vel.y < 0.0 {
            bullet.vel.x *= 0.8 * def.friction;
        } else {
            bullet.vel.x *= 0.8;
        }
        bullet.vel.y *= -def.bounce_y;
        if bullet.vel.y.abs() < 12.0 {
            bullet.vel.y = 0.0;
        }
        if bullet.vel.x.abs() < 6.0 && bullet.vel.y == 0.0 {
            bullet.vel.x = 0.0;
        }
        next.y = prev.y;
    }

    bullet.life -= dt;
    let out = next.x < -32.0
        || next.y < -64.0
        || next.x > world_size.x + 32.0
        || next.y > world_size.y + 64.0;
    if bullet.life <= 0.0 || out {
        if bullet.life <= 0.0 && !out {
            let boom = Explosion {
                pos: next,
                radius: def.explode_range,
                damage: def.damage.max(1),
                ..default()
            };
            blow_up_grenade(booms, grenades, boom, PRIMARY_LIFT);
        }
        return (ShotOutcome::Despawn, false);
    }

    // `GrenadePrimaryFire.RunWarnings` (`GrenadePrimaryFire.cs:54-106`).
    let panic = bullet.life < 0.5;
    if bullet.life < 1.0 {
        let interval = if panic { 0.0667 } else { 0.133 };
        let prev_tick = ((bullet.anim_time - dt).max(0.0) / interval).floor() as u32;
        let cur_tick = (bullet.anim_time / interval).floor() as u32;
        let glow = cur_tick % 2 == 1;
        sprite.color = if glow {
            Color::srgb(2.2, 0.35, 0.35)
        } else {
            Color::WHITE
        };
        if panic && cur_tick > prev_tick && glow && (cur_tick / 2).is_multiple_of(2) {
            emit_sfx(sfx, Sfx::TargetBeep);
            emit_vfx(vfx, VfxEvent::RedWarningPulse { pos: next });
        }
    } else if sprite.color != Color::WHITE {
        sprite.color = Color::WHITE;
    }

    transform.translation.x = next.x;
    transform.translation.y = next.y;
    let spin = (-bullet.vel.x * 0.06).clamp(-14.0, 14.0);
    transform.rotate_z(spin * dt);

    (ShotOutcome::Keep, panic)
}
