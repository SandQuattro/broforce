//! **Brommando (`id = 1`, `Brommando.cs` + `Rocket.cs` + `DrunkRocket.cs`)** —
//! exact 1-to-1 parity module.
//!
//! Extracted from `Brommando.cs`, `Rocket.cs`, `DrunkRocket.cs`, `Projectile.cs`,
//! and serialized `BROMMANDO_anim` / `Rocket` / `Rocket Drunk` prefabs:
//! - **Primary (RPG Launcher — `Brommando.UseFire` + `Rocket.cs`):**
//!   - Effective cadence `fireDelay (0.60) + fireRate (0.10) = 0.70 s`.
//!   - Launches `Rocket` from `(X + 12*dir, Y + 9)` at constant `150 px/s`
//!     (`life = 0.62 s`, `damage = 10`, `range = 32 px`), emitting smoke puffs
//!     every `0.0334 s` at `(X - sign(xI)*8, Y - 6)` (`Rocket.RunSmokeTrail`)
//!     and exploding on impact or midair lifetime expiry.
//! - **Special (5-Rocket Drunk Barrage — `Brommando.UseSpecial` / `Update` + `DrunkRocket.cs`):**
//!   - `3` specials (`originalSpecialAmmo = 3`).
//!   - Anchors `(specialX, specialY) = (X + 16*dir, Y + 6.5)` and
//!     `barageDirection = sign(dir)`, fires rocket #1 immediately, then spawns
//!     **4** staggered follow-up `DrunkRocket`s spaced `0.1333 s` apart (**5 total**)
//!     from that fixed world spot so Brommando can dodge while the salvo pours out.
//!   - Each `DrunkRocket` (`life = 1.7 s`, `damage = 10`, `range = 28 px`,
//!     `drunkSpeed = 10.0`, `acceleration = 100.0`) starts at `150 px/s`,
//!     accelerates at `+100 px/s²`, weaves via the exact dual-sine envelope
//!     `amp = clamp(0.7 - (life/1.7)² * 0.6, 0, 1)` around `±PI/2`, and pitches
//!     its sprite along its live velocity vector (`Projectile.SetRotation`).
//! - **Combat Knife (`meleeType = 0`):**
//!   - Reuses the authentic 3-stance `BroBase` knife (`row 0 cols 25..=31` standing,
//!     `row 5 cols 17..=23` dashing/jumping), combo follow-up, Fire cancel, and
//!     live grenade throwback.

use crate::assets::PlayerSprites;
use crate::assets::bro_defs::{self, BroDef, SpecialDef};
use crate::audio::{Sfx, emit_sfx};
use crate::vfx::{VfxEvent, emit_vfx};

use super::super::*;

/// `Brommando.UseFire` & `Rocket.prefab` constants.
pub(crate) const RPG_FIRE_CADENCE: f32 = 0.70; // fireDelay 0.60 + fireRate 0.10
pub(crate) const RPG_MUZZLE_X: f32 = 12.0;
pub(crate) const RPG_MUZZLE_Y: f32 = 9.0;
pub(crate) const RPG_SPEED: f32 = 150.0;
pub(crate) const ROCKET_SMOKE_STEP: f32 = 0.0334;

/// `Brommando.UseSpecial` & `Rocket Drunk.prefab` (`DrunkRocket.cs`) constants.
pub(crate) const BARRAGE_OFFSET_X: f32 = 16.0;
pub(crate) const BARRAGE_OFFSET_Y: f32 = 6.5;
pub(crate) const BARRAGE_FOLLOWUP_COUNT: u8 = 4; // 1 immediate + 4 staggered = 5 rockets
pub(crate) const BARRAGE_INTERVAL: f32 = 0.1333;
pub(crate) const DRUNK_LIFE: f32 = 1.7;
pub(crate) const DRUNK_SPEED: f32 = 10.0;
pub(crate) const DRUNK_ACCEL: f32 = 100.0;

/// Marker on Brommando's constant-speed `150 px/s` primary `Rocket` so it does
/// not receive generic booster acceleration and emits exact `0.0334 s` smoke.
#[derive(Component, Debug, Default)]
pub struct BrommandoRocket {
    pub smoke_counter: f32,
}

/// Exact `DrunkRocket.cs` per-projectile chaotic dual-sine flight state.
#[derive(Component, Debug)]
pub struct DrunkRocketState {
    pub sin_counter1: f32,
    pub sin_counter2: f32,
    pub sin_counter2_m: f32,
    pub speed: f32,
    pub base_angle: f32,
    pub base_life: f32,
    pub smoke_counter: f32,
}

impl DrunkRocketState {
    pub fn new(dir: f32, seed: u32) -> Self {
        let mut s = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let mut next01 = || -> f32 {
            s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            ((s >> 8) as f32) / ((1u32 << 24) as f32)
        };
        let r1 = next01();
        let r2 = next01();
        let r3 = next01();
        Self {
            sin_counter1: r1 * 8.0,
            sin_counter2: r2 * 8.0,
            sin_counter2_m: 2.0 + r3 * 5.0,
            speed: RPG_SPEED,
            base_angle: if dir >= 0.0 {
                std::f32::consts::FRAC_PI_2
            } else {
                -std::f32::consts::FRAC_PI_2
            },
            base_life: DRUNK_LIFE,
            smoke_counter: 0.0,
        }
    }
}

/// `Brommando.UseFire` + `FireWeapon`: launches one constant-`150 px/s` RPG
/// from `(X + 12*dir, Y + 9)`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn fire_rpg(
    commands: &mut Commands,
    player: &mut Player,
    def: &BroDef,
    sprites: &PlayerSprites,
    fb: &mut PlayerFeedback,
    pos: Vec2,
) {
    let dir = player.facing;
    player.gun_frame = 3;
    player.gun_counter = 0.0;

    let muzzle = Vec2::new(pos.x + dir * RPG_MUZZLE_X, pos.y + RPG_MUZZLE_Y);
    let pdef = def.projectile;
    commands.spawn((
        Bullet {
            vel: Vec2::new(dir * RPG_SPEED, 0.0),
            life: pdef.life,
            anim_time: 0.0,
            def: pdef,
            pierce_left: 1,
            hit_cooldown: 0.0,
        },
        BrommandoRocket::default(),
        Sprite {
            image: sprites.projectile.clone().unwrap_or_default(),
            rect: Some(Rect::new(0.0, 0.0, pdef.frame_w, pdef.frame_h)),
            custom_size: Some(Vec2::new(pdef.draw_w, pdef.draw_h)),
            flip_x: dir > 0.0,
            ..default()
        },
        Transform::from_xyz(muzzle.x, muzzle.y, Z_BULLET),
    ));

    emit_sfx(&mut fb.sfx, Sfx::Rocket);
    emit_vfx(
        &mut fb.vfx,
        VfxEvent::MuzzleFlash {
            pos: muzzle,
            facing: dir,
        },
    );
}

fn drunk_rocket_def(sdef: SpecialDef) -> bro_defs::ProjectileDef {
    bro_defs::ProjectileDef {
        class: "DrunkRocket",
        sprite: sdef.sprite,
        frame_w: sdef.frame_w,
        frame_h: sdef.frame_h,
        frames: sdef.frames,
        draw_w: sdef.draw_w,
        draw_h: sdef.draw_h,
        damage: sdef.damage.max(10),
        life: DRUNK_LIFE,
        size: 8.0,
        affect_scenery: true,
        wide: false,
        horizontal: true,
        explode_range: sdef.range.max(28.0),
        gravity: 0.0,
        bounce_x: 0.0,
        bounce_y: 0.0,
        friction: 0.0,
        max_penetrations: 0,
    }
}

#[allow(clippy::too_many_arguments)]
fn spawn_one_drunk_rocket(
    commands: &mut Commands,
    pos: Vec2,
    dir: f32,
    sdef: SpecialDef,
    simage: Handle<Image>,
    seed: u32,
    sfx: &mut Option<ResMut<Messages<Sfx>>>,
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
) {
    let rdef = drunk_rocket_def(sdef);
    commands.spawn((
        Bullet {
            vel: Vec2::new(dir * RPG_SPEED, 0.0),
            life: rdef.life,
            anim_time: 0.0,
            def: rdef,
            pierce_left: 1,
            hit_cooldown: 0.0,
        },
        DrunkRocketState::new(dir, seed),
        Sprite {
            image: simage,
            rect: Some(Rect::new(0.0, 0.0, rdef.frame_w, rdef.frame_h)),
            custom_size: Some(Vec2::new(rdef.draw_w, rdef.draw_h)),
            flip_x: dir > 0.0,
            ..default()
        },
        Transform::from_xyz(pos.x, pos.y, Z_BULLET),
    ));
    emit_sfx(sfx, Sfx::Rocket);
    emit_vfx(vfx, VfxEvent::MuzzleFlash { pos, facing: dir });
}

/// `Brommando.UseSpecial`: anchors `(specialX, specialY) = (X + 16*dir, Y + 6.5)`,
/// fires DrunkRocket #1 immediately, and arms 4 staggered follow-ups (`0.1333 s`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn start_drunk_barrage(
    commands: &mut Commands,
    sdef: SpecialDef,
    simage: Handle<Image>,
    fb: &mut PlayerFeedback,
    pos: Vec2,
    dir: f32,
) {
    let anchor = Vec2::new(pos.x + dir * BARRAGE_OFFSET_X, pos.y + BARRAGE_OFFSET_Y);
    let seed = if let Some(b) = fb.buffs.as_deref_mut() {
        b.brommando_barrage_pos = anchor;
        b.brommando_barrage_dir = dir;
        b.brommando_barrage_left = BARRAGE_FOLLOWUP_COUNT;
        b.brommando_barrage_timer = BARRAGE_INTERVAL;
        b.brommando_barrage_seq = b.brommando_barrage_seq.wrapping_add(1);
        b.brommando_barrage_seq
    } else {
        1
    };
    spawn_one_drunk_rocket(
        commands,
        anchor,
        dir,
        sdef,
        simage,
        seed.wrapping_mul(0x9E37_79B9) ^ 0x1357_2468,
        &mut fb.sfx,
        &mut fb.vfx,
    );
}

/// `Brommando.Update`: emits the remaining 4 staggered `DrunkRocket`s from the
/// anchored `(specialX, specialY)` world point every `0.1333 s`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn tick_drunk_barrage(
    commands: &mut Commands,
    b: &mut ActiveSpecialBuffs,
    sdef: SpecialDef,
    simage: Handle<Image>,
    sfx: &mut Option<ResMut<Messages<Sfx>>>,
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
    dt: f32,
) {
    if b.brommando_barrage_left == 0 {
        return;
    }
    b.brommando_barrage_timer -= dt;
    if b.brommando_barrage_timer <= 0.0 {
        b.brommando_barrage_timer = BARRAGE_INTERVAL;
        b.brommando_barrage_left -= 1;
        b.brommando_barrage_seq = b.brommando_barrage_seq.wrapping_add(1);
        let seed = b.brommando_barrage_seq.wrapping_mul(0x9E37_79B9)
            ^ ((b.brommando_barrage_left as u32) << 16)
            ^ 0x55AA_33CC;
        spawn_one_drunk_rocket(
            commands,
            b.brommando_barrage_pos,
            b.brommando_barrage_dir,
            sdef,
            simage,
            seed,
            sfx,
            vfx,
        );
    }
}

/// Exact `Rocket.RunSmokeTrail` for Brommando's constant-`150 px/s` primary RPG.
pub(crate) fn step_primary_rocket(
    bullet: &Bullet,
    rocket: &mut BrommandoRocket,
    pos: Vec2,
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
    dt: f32,
) {
    rocket.smoke_counter += dt;
    if rocket.smoke_counter > ROCKET_SMOKE_STEP {
        rocket.smoke_counter -= ROCKET_SMOKE_STEP;
        let sign = if bullet.vel.x >= 0.0 { 1.0 } else { -1.0 };
        emit_vfx(
            vfx,
            VfxEvent::RocketSmoke {
                pos: Vec2::new(pos.x - sign * 8.0, pos.y - 6.0),
            },
        );
    }
}

/// Exact `DrunkRocket.FixedUpdate` + `Rocket.RunSmokeTrail` + `Projectile.SetRotation`.
pub(crate) fn step_drunk_rocket(
    bullet: &mut Bullet,
    state: &mut DrunkRocketState,
    transform: &mut Transform,
    sprite: &mut Sprite,
    pos: Vec2,
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
    dt: f32,
) {
    let life_frac = (bullet.life / state.base_life).clamp(0.0, 1.0);
    let amp = (0.7 - life_frac * life_frac * 0.6).clamp(0.0, 1.0);
    state.sin_counter2 += dt * DRUNK_SPEED;
    state.sin_counter1 += (DRUNK_SPEED * 0.5
        + state.sin_counter2 * 0.4
        + (state.sin_counter2 * state.sin_counter2_m).sin() * DRUNK_SPEED * 2.5)
        * dt;
    let angle = state.base_angle + state.sin_counter1.sin() * amp * 0.7;
    // `Math.Point2OnCircle(angle, speed) = (sin(angle) * speed, cos(angle) * speed)`.
    bullet.vel = Vec2::new(angle.sin() * state.speed, angle.cos() * state.speed);
    state.speed += DRUNK_ACCEL * dt;

    // `Projectile.SetRotation`: orient left-facing rocket art along live flight vector.
    let facing_right = bullet.vel.x >= 0.0;
    sprite.flip_x = facing_right;
    let pitch = if facing_right {
        bullet.vel.y.atan2(bullet.vel.x.max(0.01))
    } else {
        (-bullet.vel.y).atan2((-bullet.vel.x).max(0.01))
    };
    transform.rotation = Quat::from_rotation_z(pitch);

    state.smoke_counter += dt;
    if state.smoke_counter > ROCKET_SMOKE_STEP {
        state.smoke_counter -= ROCKET_SMOKE_STEP;
        let sign = if bullet.vel.x >= 0.0 { 1.0 } else { -1.0 };
        emit_vfx(
            vfx,
            VfxEvent::RocketSmoke {
                pos: Vec2::new(pos.x - sign * 8.0, pos.y - 6.0),
            },
        );
    }
}
