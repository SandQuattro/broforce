//! **Boondock Bros (`id = 15`)** — 1-to-1 parity module matching `BoondockBro.cs`,
//! `BillyConnolly.cs`, and `PistolWhipBro.cs` in `Assembly-CSharp.dll`.
//!
//! - **Primary (`BoondockBro.UseFire` + `FireWeapon` + `RunGun`):** alternating
//!   front/back dual pistols (`frontBullet = !frontBullet`, muzzle `(X + 12*dir, Y + 8)`
//!   `gunFrame = 3` vs `(X + 2*dir, Y + 8)` `gunFrame = 6` with `6->5->4->0` skip-`3`
//!   decay), firing `BulletRambro` (`400 px/s`, `vy ∈ [-20, +20]`, `damage = 1`,
//!   `life = 0.45 s`, `fireRate = 0.15 s` with tap-to-fire bypass).
//! - **Two Simultaneous Brothers (Connor + Murphy):** spawns the second brother
//!   (`boondockbro_murphy_anim`) on mission start; follows Lead Bro with `0.15 s`
//!   delayed `CopyCat` motion & staggered dual-pistol fire (2× firepower!), and
//!   warps back with `1.0 s` invulnerability if left off-screen (`> 150 px`).
//! - **Brother Promotion & ENRAGED Mode (`ReduceLives` / `SwitchToLeadBro` / `SetEnraged`):**
//!   if Lead Bro takes lethal damage while Trailing Bro is alive, Trailing Bro is
//!   promoted seamlessly to Lead Bro (zero lives lost!); if either brother or
//!   Billy Connolly falls, surviving brother(s) enter **ENRAGED MODE** (`5.6 s`,
//!   first `0.6 s` `±1 px` rage-shake + `1.0 s` invuln, **`1.5×` speed**,
//!   **`4×` fire rate (`0.0375 s`)**, pulsing crimson tint).
//! - **Dual-Mode Special (`BoondockBro.UseSpecial`, `special_ammo = 1`):**
//!   - If Trailing Bro is dead -> **resurrects the fallen brother**!
//!   - If both brothers are alive and Father Il Duce (`BillyConnolly`) is not
//!     summoned -> **summons Billy Connolly** (`boondockbro_leeroy_anim` +
//!     `boondockbro_leeroy_gun_anim`), who follows in `Conga` and switches to
//!     autonomous `Aggro` (`140 px` scan every `0.3 s`, `1.3×` charge speed,
//!     up to `4.0 s` per target) unloading **heavy `damage = 5` dual pistols**!
//! - **Custom Melee (`BoondockBro : PistolWhipBro`, `meleeType = 12`):** shares
//!   the exact `PistolWhipBro` melee (`row 8 cols 27..=31`, `damage = 4`, `(150, 0)`,
//!   `TryMeleeTerrain` `2 dmg`, Fire cancel) wired in `update.rs`.

use bevy::prelude::*;

use crate::assets::{PlayerSprites, bro_defs::BroDef};
use crate::audio::{Sfx, emit_sfx};
use crate::coop::{PlayerSlot, slot_of};
use crate::doodads::{EnemyBullet, Mook, PureEvil};
use crate::terrain::{
    TerrainGrid, collides_solid_centered, move_and_collide, standing_on_solid, sweep_solid_centered,
};
use crate::vfx::{VfxEvent, emit_vfx};

use super::super::movement::{DASH_SPEED, frame_rect, gun_offset};
use super::super::{
    Action, ActiveSpecialBuffs, BODY_SIZE, BroEntityEnv, Bullet, GRAVITY, GUN_ANIM_STEP, Player,
    PlayerFeedback, PlayerIntro, PlayerLife, SPRITE_OFFSET_Y, TERRAIN_HALF, Z_BULLET, Z_PLAYER,
};

/// `BoondockBro` weapon & rage constants (`BoondockBro.cs`).
pub(crate) const PRIMARY_SPEED: f32 = 400.0;
pub(crate) const PRIMARY_Y_SPREAD: f32 = 20.0;
pub(crate) const PRIMARY_DAMAGE: i32 = 1;
pub(crate) const PRIMARY_LIFE: f32 = 0.45;
pub(crate) const BASE_FIRE_RATE: f32 = 0.15;
pub(crate) const FRONT_MUZZLE_X: f32 = 12.0;
pub(crate) const BACK_MUZZLE_X: f32 = 2.0;
pub(crate) const MUZZLE_Y: f32 = 8.0;

pub(crate) const ENRAGED_DURATION: f32 = 5.6;
pub(crate) const ENRAGED_FREEZE_ABOVE: f32 = 5.0;
pub(crate) const ENRAGED_SPEED_MULT: f32 = 1.5;
pub(crate) const ENRAGED_FIRE_RATE_DIV: f32 = 4.0;
pub(crate) const ENRAGED_INVULN: f32 = 1.0;

pub(crate) const TRAIL_DELAY: f32 = 0.15;
pub(crate) const OFFSCREEN_WARP_DIST: f32 = 150.0;

/// `BillyConnolly.cs` autonomous AI & heavy pistol constants.
pub(crate) const BILLY_DAMAGE: i32 = 5;
pub(crate) const BILLY_AGGRO_RANGE: f32 = 140.0;
pub(crate) const BILLY_AGGRO_SPEED_MULT: f32 = 1.3;
pub(crate) const BILLY_AGGRO_MAX_TIME: f32 = 4.0;
pub(crate) const BILLY_AGGRO_CHECK_DELAY: f32 = 0.3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoondockCompanionKind {
    TrailingBro,
    BillyConnolly,
}

/// Active AI companion belonging to Boondock Bros (either the twin brother
/// Murphy/Connor or Father Il Duce `BillyConnolly`).
#[derive(Component, Debug)]
pub struct BoondockCompanion {
    pub kind: BoondockCompanionKind,
    pub vel: Vec2,
    pub facing: f32,
    pub grounded: bool,
    pub run_time: f32,
    pub fire_timer: f32,
    pub front_bullet: bool,
    pub gun_frame: i32,
    pub gun_counter: f32,
    pub gun_entity: Option<Entity>,
    pub invuln: f32,
    pub aggro_target: Option<Entity>,
    pub aggro_timer: f32,
    pub aggro_check: f32,
    pub rng: u32,
}

/// Child gun sprite for a `BoondockCompanion`.
#[derive(Component, Debug, Default)]
pub struct BoondockCompanionGun;

/// One historical sample of Lead Bro's motion for `0.15 s` `CopyCat` following.
#[derive(Clone, Copy, Debug)]
pub struct BoondockTrailSample {
    pub age: f32,
    pub pos: Vec2,
    pub facing: f32,
    pub firing: bool,
    pub sprinting: bool,
}

fn next_unit(rng: &mut u32) -> f32 {
    if *rng == 0 {
        *rng = 0xB00D_0C55;
    }
    *rng = rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    ((*rng >> 8) as f32) / ((1u32 << 24) as f32)
}

/// Triggers `BoondockBro.SetEnraged(true)` (`5.6 s`, `4×` fire rate, `1.5×`
/// speed, first `0.6 s` dramatic rage-shake, `1.0 s` invulnerability).
pub(crate) fn trigger_enraged(
    b: &mut ActiveSpecialBuffs,
    pos: Vec2,
    life: Option<&mut PlayerLife>,
) {
    b.boondock_enraged_timer = ENRAGED_DURATION;
    b.boondock_enrage_pos = pos;
    if let Some(l) = life {
        l.invuln = l.invuln.max(ENRAGED_INVULN);
    }
}

/// Pulsing crimson rage tint from `BoondockBro.Update` (`r = 0.5 + sin(t*25)*0.33`).
pub(crate) fn enraged_tint(elapsed: f32) -> Color {
    let r = (0.62 + (elapsed * 25.0).sin() * 0.36).clamp(0.25, 1.0);
    Color::srgb(r, 0.14, 0.14)
}

/// `BoondockBro.UseFire` + `FireWeapon`: alternating front (`X + 12*dir`, `gunFrame 3`)
/// and back (`X + 2*dir`, `gunFrame 6`) dual pistols firing `BulletRambro`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn fire_dual_pistols(
    commands: &mut Commands,
    player: &mut Player,
    def: &BroDef,
    sprites: &PlayerSprites,
    fb: &mut PlayerFeedback,
    rng: &mut u32,
    pos: Vec2,
) {
    let dir = player.facing;
    let mut hangs = false;
    let front = fb
        .buffs
        .as_deref_mut()
        .map(|b| {
            hangs = b.ride.is_some();
            b.dual_muzzle_alt = !b.dual_muzzle_alt && !hangs;
            b.dual_muzzle_alt
        })
        .unwrap_or(true);
    let muzzle_x = if front { FRONT_MUZZLE_X } else { BACK_MUZZLE_X };
    let origin = Vec2::new(pos.x + dir * muzzle_x, pos.y + MUZZLE_Y);
    player.gun_frame = if front || hangs { 3 } else { 6 };
    player.gun_counter = 0.0;

    let vy = (next_unit(rng) * 2.0 - 1.0) * PRIMARY_Y_SPREAD;
    spawn_pistol_bullet(
        commands,
        def,
        sprites,
        origin,
        Vec2::new(dir * PRIMARY_SPEED, vy),
        PRIMARY_DAMAGE,
    );
    emit_sfx(&mut fb.sfx, Sfx::BroPrimary);
    emit_vfx(
        &mut fb.vfx,
        VfxEvent::MuzzleFlash {
            pos: origin,
            facing: dir,
        },
    );
}

fn spawn_pistol_bullet(
    commands: &mut Commands,
    def: &BroDef,
    sprites: &PlayerSprites,
    origin: Vec2,
    vel: Vec2,
    damage: i32,
) {
    let mut pdef = def.projectile;
    pdef.damage = damage;
    pdef.life = PRIMARY_LIFE;
    let image = sprites.projectile.clone().unwrap_or_default();
    commands.spawn((
        Bullet {
            vel,
            life: pdef.life,
            anim_time: 0.0,
            def: pdef,
            pierce_left: 0,
            hit_cooldown: 0.0,
        },
        Sprite {
            image,
            rect: Some(Rect::new(0.0, 0.0, pdef.frame_w, pdef.frame_h)),
            custom_size: Some(Vec2::new(pdef.draw_w, pdef.draw_h)),
            flip_x: vel.x < 0.0,
            ..default()
        },
        Transform::from_xyz(origin.x, origin.y, Z_BULLET),
    ));
}

/// Spawns either the Trailing Bro (Murphy/Connor) or Father Il Duce (`BillyConnolly`)
/// with its own child gun sprite (`15_gun.rgba` or `15_connolly_gun.rgba`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn spawn_companion(
    commands: &mut Commands,
    sprites: &PlayerSprites,
    slot: PlayerSlot,
    kind: BoondockCompanionKind,
    lead_is_murphy: bool,
    pos: Vec2,
    facing: f32,
    seed: u32,
) -> Entity {
    let (body_img, gun_img, z_bias) = match kind {
        BoondockCompanionKind::TrailingBro => {
            let body = if lead_is_murphy {
                sprites.body.clone()
            } else {
                sprites
                    .alt_body
                    .clone()
                    .unwrap_or_else(|| sprites.body.clone())
            };
            (body, sprites.gun.clone(), -0.15)
        }
        BoondockCompanionKind::BillyConnolly => {
            let body = sprites
                .special
                .clone()
                .unwrap_or_else(|| sprites.body.clone());
            let gun = sprites
                .alt_gun
                .clone()
                .unwrap_or_else(|| sprites.gun.clone());
            (body, gun, -0.30)
        }
    };
    let parent = commands
        .spawn((
            Sprite {
                image: body_img,
                rect: Some(frame_rect(0, 0)),
                custom_size: Some(Vec2::splat(BODY_SIZE)),
                flip_x: facing < 0.0,
                ..default()
            },
            Transform::from_xyz(pos.x, pos.y + SPRITE_OFFSET_Y, Z_PLAYER + z_bias),
            slot,
            BoondockCompanion {
                kind,
                vel: Vec2::ZERO,
                facing,
                grounded: false,
                run_time: 0.0,
                fire_timer: 0.06,
                front_bullet: false,
                gun_frame: 0,
                gun_counter: 0.0,
                gun_entity: None,
                invuln: 0.65,
                aggro_target: None,
                aggro_timer: 0.0,
                aggro_check: 0.15,
                rng: seed | 1,
            },
        ))
        .id();
    let gun = commands
        .spawn((
            Sprite {
                image: gun_img,
                rect: Some(frame_rect(0, 0)),
                custom_size: Some(Vec2::splat(BODY_SIZE)),
                flip_x: facing < 0.0,
                ..default()
            },
            Transform::from_xyz(0.0, 0.0, 0.05),
            BoondockCompanionGun,
        ))
        .id();
    commands.entity(parent).add_child(gun);
    commands.entity(parent).insert(BoondockCompanion {
        kind,
        vel: Vec2::ZERO,
        facing,
        grounded: false,
        run_time: 0.0,
        fire_timer: 0.06,
        front_bullet: false,
        gun_frame: 0,
        gun_counter: 0.0,
        gun_entity: Some(gun),
        invuln: 0.65,
        aggro_target: None,
        aggro_timer: 0.0,
        aggro_check: 0.15,
        rng: seed | 1,
    });
    parent
}

/// `BoondockBro.UseSpecial`:
/// - If Trailing Bro is dead -> resurrects the fallen brother!
/// - Else if Billy Connolly is not active -> summons Father Il Duce (`BillyConnolly`)!
/// - Returns `true` if a companion was spawned (ammo spent), `false` otherwise.
pub(crate) fn activate_special(
    commands: &mut Commands,
    sprites: &PlayerSprites,
    fb: &mut PlayerFeedback,
    pos: Vec2,
    facing: f32,
) -> bool {
    let Some(b) = fb.buffs.as_deref_mut() else {
        return false;
    };
    if !b.boondock_trail_alive {
        let spawn_pos = Vec2::new(pos.x - facing * 6.0, pos.y);
        spawn_companion(
            commands,
            sprites,
            b.slot,
            BoondockCompanionKind::TrailingBro,
            b.boondock_lead_is_murphy,
            spawn_pos,
            facing,
            0x2201_CAFE,
        );
        b.boondock_trail_alive = true;
        b.boondock_trail_pos = spawn_pos;
        emit_sfx(&mut fb.sfx, Sfx::Rescue);
        return true;
    }
    if !b.boondock_connolly_alive {
        let spawn_pos = Vec2::new(pos.x - facing * 10.0, pos.y);
        spawn_companion(
            commands,
            sprites,
            b.slot,
            BoondockCompanionKind::BillyConnolly,
            b.boondock_lead_is_murphy,
            spawn_pos,
            facing,
            0xC044_0117,
        );
        b.boondock_connolly_alive = true;
        emit_sfx(&mut fb.sfx, Sfx::Rescue);
        return true;
    }
    false
}

/// Steps Boondock Bros' companions:
/// - Auto-spawns Trailing Bro (Murphy) on start as Boondock (`id == 15`).
/// - Handles `SwitchToLeadBro` promotion when Lead Bro dies with Trailing Bro alive.
/// - Runs `CopyCat` delayed follow + staggered dual-pistol firing for Trailing Bro.
/// - Runs `Conga` + autonomous `Aggro` (`140 px`, `1.3×` speed, `5 dmg` heavy pistols)
///   for Father Il Duce (`BillyConnolly`).
/// - Detects enemy bullet hits on companions -> blood burst + **ENRAGED MODE** (`5.6 s`).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_boondock_companions(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    mut env: BroEntityEnv,
    mut player_q: Query<
        (
            &Player,
            &Transform,
            &mut Sprite,
            Option<&mut PlayerLife>,
            Option<&PlayerIntro>,
            Option<&PlayerSlot>,
        ),
        (
            Without<BoondockCompanion>,
            Without<BoondockCompanionGun>,
            Without<EnemyBullet>,
            Without<Mook>,
            Without<PureEvil>,
        ),
    >,
    mut companions: Query<
        (
            Entity,
            &mut BoondockCompanion,
            &mut Transform,
            &mut Sprite,
            Option<&PlayerSlot>,
        ),
        (
            Without<Player>,
            Without<BoondockCompanionGun>,
            Without<EnemyBullet>,
            Without<Mook>,
            Without<PureEvil>,
        ),
    >,
    mut comp_guns: Query<
        (&mut Transform, &mut Sprite),
        (
            With<BoondockCompanionGun>,
            Without<BoondockCompanion>,
            Without<Player>,
            Without<EnemyBullet>,
            Without<Mook>,
            Without<PureEvil>,
        ),
    >,
    enemies_mook: Query<
        (Entity, &Mook, &Transform),
        (
            Without<Player>,
            Without<BoondockCompanion>,
            Without<BoondockCompanionGun>,
            Without<EnemyBullet>,
        ),
    >,
    enemies_evil: Query<
        (Entity, &PureEvil, &Transform),
        (
            Without<Player>,
            Without<BoondockCompanion>,
            Without<BoondockCompanionGun>,
            Without<EnemyBullet>,
            Without<Mook>,
        ),
    >,
    enemy_bullets: Query<
        (Entity, &Transform),
        (
            With<EnemyBullet>,
            Without<Player>,
            Without<BoondockCompanion>,
            Without<BoondockCompanionGun>,
        ),
    >,
) {
    if env.paused() {
        return;
    }
    env.for_each_player(|env| {
        let me = env.slot();
        let Some(def) = env.def().filter(|def| def.id == 15) else {
            for (e, .., slot) in &companions {
                if slot_of(slot) == me {
                    commands.entity(e).try_despawn();
                }
            }
            if let Some(b) = env.fb.buffs.as_deref_mut() {
                b.boondock_trail_alive = false;
                b.boondock_connolly_alive = false;
                b.boondock_initial_spawned = false;
                b.boondock_promote_trail = false;
                b.boondock_enraged_timer = 0.0;
                b.boondock_history.clear();
            }
            return;
        };
        let Some(sprites) = env.bros.sprites(me) else {
            return;
        };
        let lead_fires = env.input().fire_held;
        let Some(b) = env.fb.buffs.as_deref_mut() else {
            return;
        };
        let dt = time.delta_secs().clamp(0.0, 0.0334);
        let elapsed = time.elapsed_secs();

        let hero = (player_q.iter_mut()).find(|(.., slot)| slot_of(*slot) == me);
        let Some((player, ptf, mut pbody, mut plife, pintro, _)) = hero else {
            return;
        };
        if pintro.is_some_and(|i| i.pending) {
            return;
        }
        if plife.as_deref().is_some_and(|l| l.dead && l.hit_applied) {
            // Full squad death (`RecallBro`): clear companions cleanly only after
            // `update_player_life` confirmed no `SwitchToLeadBro` promotion occurred.
            for (e, .., slot) in &companions {
                if slot_of(slot) == me {
                    commands.entity(e).try_despawn();
                }
            }
            b.boondock_trail_alive = false;
            b.boondock_connolly_alive = false;
            b.boondock_initial_spawned = false;
            return;
        }

        let lead_pos = ptf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
        let lead_firing = lead_fires && player.wall_dir == 0 && !player.using_special;

        // Handle `SwitchToLeadBro` promotion: swap player body texture to the promoted
        // brother and despawn the old trailing companion entity!
        let promoted_this_frame = std::mem::take(&mut b.boondock_promote_trail);
        if promoted_this_frame {
            pbody.image = if b.boondock_lead_is_murphy {
                sprites
                    .alt_body
                    .clone()
                    .unwrap_or_else(|| sprites.body.clone())
            } else {
                sprites.body.clone()
            };
            for (e, comp, _, _, slot) in &companions {
                if slot_of(slot) == me && comp.kind == BoondockCompanionKind::TrailingBro {
                    commands.entity(e).try_despawn();
                }
            }
        }

        // Auto-spawn Trailing Bro (Murphy) on first live frame (`BoondockBro.Start`).
        let mut just_spawned_trail = false;
        if !b.boondock_initial_spawned {
            b.boondock_initial_spawned = true;
            let has_trail = companions.iter().any(|(_, c, _, _, slot)| {
                slot_of(slot) == me && c.kind == BoondockCompanionKind::TrailingBro
            });
            if !has_trail {
                let spawn_pos = Vec2::new(lead_pos.x - player.facing * 6.0, lead_pos.y);
                spawn_companion(
                    &mut commands,
                    sprites,
                    me,
                    BoondockCompanionKind::TrailingBro,
                    b.boondock_lead_is_murphy,
                    spawn_pos,
                    player.facing,
                    0x1515_BEEF,
                );
                just_spawned_trail = true;
                b.boondock_trail_alive = true;
                b.boondock_trail_pos = spawn_pos;
            }
        }

        // Tick Enraged timer (`BoondockBro.Update`).
        if b.boondock_enraged_timer > 0.0 {
            b.boondock_enraged_timer = (b.boondock_enraged_timer - dt).max(0.0);
        }
        let enraged = b.boondock_enraged_timer > 0.0;
        let rage_freeze = b.boondock_enraged_timer > ENRAGED_FREEZE_ABOVE;

        // Record Lead Bro trail history for `0.15 s` `CopyCat` following.
        for s in &mut b.boondock_history {
            s.age += dt;
        }
        b.boondock_history.retain(|s| s.age <= 0.45);
        let now = BoondockTrailSample {
            age: 0.0,
            pos: lead_pos,
            facing: player.facing,
            firing: lead_firing,
            sprinting: b.sprint.active,
        };
        b.boondock_history.push(now);
        let delayed = b
            .boondock_history
            .iter()
            .min_by(|a, c| {
                (a.age - TRAIL_DELAY)
                    .abs()
                    .total_cmp(&(c.age - TRAIL_DELAY).abs())
            })
            .copied()
            .unwrap_or(now);

        // Gather live enemies for Billy Connolly's `Aggro` scanner.
        let mut live_enemies: Vec<(Entity, Vec2)> = Vec::new();
        for (e, m, tf) in &enemies_mook {
            if m.alive {
                live_enemies.push((
                    e,
                    tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y),
                ));
            }
        }
        for (e, pe, tf) in &enemies_evil {
            if pe.alive {
                live_enemies.push((e, tf.translation.truncate() - Vec2::new(0.0, 12.0)));
            }
        }

        let mut trail_alive = false;
        let mut trail_pos_out = lead_pos;
        let mut connolly_alive = false;
        let mut companion_died = false;
        let mut consumed_bullets: Vec<Entity> = Vec::new();

        for (entity, mut comp, mut tf, mut sprite, slot) in &mut companions {
            if slot_of(slot) != me {
                continue;
            }
            if promoted_this_frame && comp.kind == BoondockCompanionKind::TrailingBro {
                continue;
            }
            let mut pos = tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
            if comp.invuln > 0.0 {
                comp.invuln = (comp.invuln - dt).max(0.0);
            }

            // Check enemy bullet hits on companion (`ReduceLives` -> Enrage survivors!).
            if comp.invuln <= 0.0 {
                let hit_center = pos + Vec2::new(0.0, 10.0);
                let mut struck = false;
                for (be, btf) in &enemy_bullets {
                    if consumed_bullets.contains(&be) {
                        continue;
                    }
                    if btf.translation.truncate().distance(hit_center) <= 10.0 {
                        consumed_bullets.push(be);
                        commands.entity(be).try_despawn();
                        struck = true;
                        break;
                    }
                }
                if struck || pos.y < -64.0 {
                    emit_sfx(&mut env.fb.sfx, Sfx::Hurt);
                    emit_vfx(
                        &mut env.fb.vfx,
                        VfxEvent::BloodBurst {
                            pos: hit_center,
                            count: 10,
                            big: true,
                        },
                    );
                    commands.entity(entity).try_despawn();
                    companion_died = true;
                    continue;
                }
            }

            let is_billy = comp.kind == BoondockCompanionKind::BillyConnolly;
            let base_speed = def.speed;
            let mut want_fire = false;
            let mut move_dir: f32 = 0.0;
            let mut want_jump = false;

            if rage_freeze {
                // `BoondockBro.Update`: during the first 0.6s of Enraged, jitter in place!
                comp.vel = Vec2::ZERO;
            } else if is_billy {
                // --- `BillyConnolly.Update` + `CheckInput` (`Conga` <-> `Aggro`) ---
                let mut target_pos: Option<Vec2> = None;
                if let Some(tid) = comp.aggro_target {
                    comp.aggro_timer += dt;
                    if comp.aggro_timer <= BILLY_AGGRO_MAX_TIME
                        && let Some((_, ep)) = live_enemies.iter().find(|(e, _)| *e == tid)
                    {
                        target_pos = Some(*ep);
                    } else {
                        comp.aggro_target = None;
                        comp.aggro_timer = 0.0;
                        comp.aggro_check = 0.3;
                    }
                }
                if target_pos.is_none() {
                    comp.aggro_check -= dt;
                    if comp.aggro_check <= 0.0 {
                        comp.aggro_check = BILLY_AGGRO_CHECK_DELAY;
                        // `BillyConnolly.CheckForAggroTarget`: nearest enemy within 140 px.
                        let mut best: Option<(Entity, Vec2, f32)> = None;
                        for &(e, ep) in &live_enemies {
                            let d_lead = ep.distance(lead_pos);
                            let d_self = ep.distance(pos);
                            let d = d_lead.min(d_self);
                            if d <= BILLY_AGGRO_RANGE && best.is_none_or(|(_, _, bd)| d < bd) {
                                best = Some((e, ep, d));
                            }
                        }
                        if let Some((e, ep, _)) = best {
                            comp.aggro_target = Some(e);
                            comp.aggro_timer = 0.0;
                            target_pos = Some(ep);
                        }
                    }
                }

                if let Some(ep) = target_pos {
                    let dx = ep.x - pos.x;
                    let dy = ep.y - pos.y;
                    if dx.abs() > 14.0 {
                        move_dir = dx.signum();
                        comp.facing = move_dir;
                    } else if dx.abs() > 1.0 {
                        comp.facing = dx.signum();
                    }
                    if dy > 14.0 && comp.grounded {
                        want_jump = true;
                    }
                    let eye = pos + Vec2::new(0.0, 8.0);
                    let tgt = ep + Vec2::new(0.0, 8.0);
                    let clear_los = !sweep_solid_centered(&grid, eye, tgt, Vec2::splat(2.0));
                    if (dy.abs() < 24.0 && clear_los) || ep.distance(pos) < 32.0 {
                        want_fire = true;
                        if (elapsed % 0.8) < 0.4 {
                            move_dir = 0.0;
                        }
                    }
                } else {
                    // `Conga` mode: trail 12 px behind Lead Bro, warp if far off-screen.
                    if pos.distance(lead_pos) > OFFSCREEN_WARP_DIST + 40.0 {
                        pos = Vec2::new(lead_pos.x - player.facing * 12.0, lead_pos.y);
                        comp.vel = Vec2::ZERO;
                        comp.invuln = comp.invuln.max(1.0);
                    } else {
                        let goal_x = delayed.pos.x - delayed.facing * 12.0;
                        let dx = goal_x - pos.x;
                        if dx.abs() > 4.0 {
                            move_dir = dx.signum();
                            comp.facing = move_dir;
                        } else {
                            comp.facing = delayed.facing;
                        }
                        if delayed.pos.y > pos.y + 14.0 && comp.grounded {
                            want_jump = true;
                        }
                        want_fire = delayed.firing;
                    }
                }
            } else {
                // --- `BoondockBro` Trailing Bro (`CopyCat` + off-screen catch-up) ---
                if pos.distance(lead_pos) > OFFSCREEN_WARP_DIST {
                    pos = Vec2::new(lead_pos.x - player.facing * 6.0, lead_pos.y);
                    comp.vel = Vec2::ZERO;
                    comp.invuln = comp.invuln.max(1.0);
                } else {
                    let goal_x = delayed.pos.x - delayed.facing * 6.0;
                    let dx = goal_x - pos.x;
                    if dx.abs() > 3.0 {
                        move_dir = dx.signum();
                        comp.facing = move_dir;
                    } else {
                        comp.facing = delayed.facing;
                    }
                    if delayed.pos.y > pos.y + 14.0 && comp.grounded {
                        want_jump = true;
                    }
                    want_fire = delayed.firing;
                }
            }

            // Physics step with terrain collision & obstacle hop.
            let sprinting = delayed.sprinting && comp.aggro_target.is_none();
            let mut move_speed = if enraged {
                base_speed * ENRAGED_SPEED_MULT
            } else if is_billy && comp.aggro_target.is_some() {
                base_speed * BILLY_AGGRO_SPEED_MULT
            } else {
                base_speed
            };
            if sprinting {
                move_speed *= DASH_SPEED;
            }
            if !rage_freeze {
                if move_dir != 0.0 {
                    // Hop over a 1-tile wall when running toward goal.
                    let wall_probe = pos + Vec2::new(move_dir * (TERRAIN_HALF.x + 3.0), 6.0);
                    if comp.grounded
                        && collides_solid_centered(&grid, wall_probe, Vec2::new(2.0, 4.0))
                    {
                        want_jump = true;
                    }
                    comp.vel.x = move_dir * move_speed;
                } else {
                    comp.vel.x *= (1.0 - dt * 18.0).max(0.0);
                    if comp.vel.x.abs() < 4.0 {
                        comp.vel.x = 0.0;
                    }
                }
                if want_jump && comp.grounded {
                    comp.vel.y = def.jump_force;
                    comp.grounded = false;
                }
                comp.vel.y = (comp.vel.y - GRAVITY * dt).max(def.max_fall_speed);
                let (moved_pos, hit_x, hit_y) =
                    move_and_collide(&grid, pos, TERRAIN_HALF, comp.vel * dt);
                pos = moved_pos;
                if hit_x {
                    comp.vel.x = 0.0;
                }
                if hit_y {
                    comp.vel.y = 0.0;
                }
                comp.grounded = standing_on_solid(&grid, pos, TERRAIN_HALF.x);
            }

            // Companion firing (`BoondockBro.RunFiring` / `BillyConnolly`: `5 dmg`!).
            let comp_fire_rate = if enraged {
                BASE_FIRE_RATE / ENRAGED_FIRE_RATE_DIV
            } else {
                BASE_FIRE_RATE
            };
            comp.fire_timer = (comp.fire_timer - dt).max(0.0);
            if want_fire && !rage_freeze && comp.fire_timer <= 0.0 {
                comp.fire_timer = comp_fire_rate;
                comp.front_bullet = !comp.front_bullet;
                let mx = if comp.front_bullet {
                    FRONT_MUZZLE_X
                } else {
                    BACK_MUZZLE_X
                };
                let origin = Vec2::new(pos.x + comp.facing * mx, pos.y + MUZZLE_Y);
                comp.gun_frame = if comp.front_bullet { 3 } else { 6 };
                comp.gun_counter = 0.0;
                let vy = (next_unit(&mut comp.rng) * 2.0 - 1.0) * PRIMARY_Y_SPREAD;
                let dmg = if is_billy {
                    BILLY_DAMAGE
                } else {
                    PRIMARY_DAMAGE
                };
                spawn_pistol_bullet(
                    &mut commands,
                    &def,
                    sprites,
                    origin,
                    Vec2::new(comp.facing * PRIMARY_SPEED, vy),
                    dmg,
                );
                emit_sfx(&mut env.fb.sfx, Sfx::BroPrimary);
                emit_vfx(
                    &mut env.fb.vfx,
                    VfxEvent::MuzzleFlash {
                        pos: origin,
                        facing: comp.facing,
                    },
                );
            }

            // `BoondockBro.RunGun`: back-gun `6->5->4->0` skip-`3` decay.
            comp.gun_counter += dt;
            while comp.gun_counter > GUN_ANIM_STEP {
                comp.gun_counter -= GUN_ANIM_STEP;
                if comp.gun_frame > 0 {
                    comp.gun_frame -= 1;
                    if comp.gun_frame == 3 {
                        comp.gun_frame = 0;
                    }
                }
            }

            // Animate body & child gun sprite.
            let shake_off = if rage_freeze {
                Vec2::new(
                    (next_unit(&mut comp.rng) * 2.0 - 1.0) * 1.2,
                    (next_unit(&mut comp.rng) * 2.0 - 1.0) * 1.2,
                )
            } else {
                Vec2::ZERO
            };
            tf.translation.x = pos.x + shake_off.x;
            tf.translation.y = pos.y + SPRITE_OFFSET_Y + shake_off.y;
            sprite.flip_x = comp.facing < 0.0;
            let (body_col, body_row, action) = if !comp.grounded {
                let col = if comp.vel.y > 40.0 { 1 } else { 3 };
                (col, 2, Action::Air)
            } else if comp.vel.x.abs() > 12.0 {
                comp.run_time += dt;
                let f = ((comp.run_time / 0.055) as usize) % 8;
                if sprinting {
                    (f, 3, Action::Sprint)
                } else {
                    (f, 1, Action::Run)
                }
            } else {
                comp.run_time = 0.0;
                (0, 0, Action::Idle)
            };
            sprite.rect = Some(frame_rect(body_col, body_row));
            let tint = if enraged {
                enraged_tint(elapsed)
            } else {
                Color::WHITE
            };
            sprite.color = tint;

            if let Some(ge) = comp.gun_entity
                && let Ok((mut gtf, mut gsp)) = comp_guns.get_mut(ge)
            {
                let off = gun_offset(action, comp.vel.y);
                gtf.translation.x = off.x * comp.facing;
                gtf.translation.y = off.y;
                gsp.flip_x = comp.facing < 0.0;
                let (gc, gr) = if comp.gun_frame > 0 {
                    (comp.gun_frame as usize, 0)
                } else if action.is_run() {
                    (body_col % 8, 1)
                } else {
                    (0, 0)
                };
                gsp.rect = Some(frame_rect(gc, gr));
                gsp.color = tint;
            }

            if is_billy {
                connolly_alive = true;
            } else {
                trail_alive = true;
                trail_pos_out = pos;
            }
        }

        b.boondock_trail_alive = trail_alive || just_spawned_trail;
        if trail_alive {
            b.boondock_trail_pos = trail_pos_out;
        }
        b.boondock_connolly_alive = connolly_alive;

        if companion_died {
            trigger_enraged(b, lead_pos, plife.as_deref_mut());
        }
    });
}
